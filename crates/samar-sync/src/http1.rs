//! Nejmenší klient HTTP/1.1 pro WebDAV. Knihovna `ureq` zná jen běžné metody a `PROPFIND` ani
//! `MKCOL` odmítne, proto se mluví s HTTP přímo (a s TLS přes `rustls`). Jedno spojení na požadavek
//! (`Connection: close`), bez přesměrování, s omezením velikosti odpovědi a časovými limity.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

/// Odpověď serveru.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Je z odpovědi poznat, kde končí (délka, bloky, nebo stav bez těla)? Jinak ji ukončuje až
    /// zavření spojení a po resetu může být zkrácená.
    fn has_known_end(&self) -> bool {
        matches!(self.status, 204 | 304)
            || self
                .header("content-length")
                .is_some_and(|v| v.parse::<usize>().is_ok())
            || self
                .header("transfer-encoding")
                .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    }
}

struct Target<'a> {
    https: bool,
    host: &'a str,
    port: u16,
    path: &'a str,
}

fn parse_url(url: &str) -> Result<Target<'_>, String> {
    let (https, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("Adresa musí začínat https:// nebo http://.".to_owned());
    };
    let (authority, path) = rest
        .find('/')
        .map_or((rest, "/"), |i| (&rest[..i], &rest[i..]));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') || host.starts_with('[') => (
            host,
            port.parse::<u16>()
                .map_err(|_| "Neplatný port v adrese.".to_owned())?,
        ),
        _ => (authority, if https { 443 } else { 80 }),
    };
    if host.is_empty() || host.contains('@') {
        return Err("Neplatná adresa serveru.".to_owned());
    }
    Ok(Target {
        https,
        host,
        port,
        path,
    })
}

fn clean(value: &str) -> Result<&str, String> {
    if value.contains(['\r', '\n', '\0']) {
        Err("Hlavička nesmí obsahovat konec řádku.".to_owned())
    } else {
        Ok(value)
    }
}

fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    // rustls 0.23.48 deprecated the ring provider because it has no post-quantum key exchange. Switching to
    // aws-lc-rs would add a C/CMake build to every target (Android included); ring stays supported in 0.23.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map(|builder| Arc::new(builder.with_root_certificates(roots).with_no_client_auth()))
        .map_err(|e| format!("TLS nejde nastavit: {e}"))
}

/// Pošle požadavek a přečte celou odpověď (nejvýš `max_body` bajtů těla).
pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, String)],
    body: &[u8],
    max_body: usize,
    timeout: Duration,
) -> Result<Response, String> {
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("Neplatná metoda HTTP.".to_owned());
    }
    let target = parse_url(clean(url)?)?;
    let address = (target.host, target.port)
        .to_socket_addrs()
        .map_err(|e| format!("Server „{}“ se nepodařilo najít: {e}", target.host))?
        .next()
        .ok_or_else(|| format!("Server „{}“ nemá adresu.", target.host))?;
    let tcp = TcpStream::connect_timeout(&address, timeout)
        .map_err(|e| format!("Server neodpovídá: {e}"))?;
    tcp.set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    tcp.set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;

    let host_header =
        if (target.https && target.port == 443) || (!target.https && target.port == 80) {
            target.host.to_owned()
        } else {
            format!("{}:{}", target.host, target.port)
        };
    let mut head = format!(
        "{method} {} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: Samar/{}\r\nConnection: close\r\nContent-Length: {}\r\n",
        target.path,
        env!("CARGO_PKG_VERSION"),
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{}: {}\r\n", clean(name)?, clean(value)?));
    }
    head.push_str("\r\n");

    let mut raw = Vec::new();
    let limit = (max_body as u64).saturating_add(64 * 1024);
    // Krátké tělo jde ven spolu s hlavičkou, aby server neodpověděl dřív, než dorazí.
    let mut first = head.into_bytes();
    let rest = if body.len() <= SMALL_BODY {
        first.extend_from_slice(body);
        &[][..]
    } else {
        body
    };
    // Vrátí chybu spojení, při které mohla odpověď přesto dorazit celá.
    let exchange =
        |stream: &mut dyn ReadWrite, raw: &mut Vec<u8>| -> Result<Option<String>, String> {
            let sent = stream
                .write_all(&first)
                .and_then(|()| stream.write_all(rest))
                .and_then(|()| stream.flush());
            let cut = match sent {
                Ok(()) => None,
                Err(e) if is_cut(&e) => Some(e.to_string()),
                Err(e) => return Err(e.to_string()),
            };
            match stream.take_read(limit, raw) {
                Ok(()) => Ok(cut),
                // Server zavřel TLS bez close_notify: data už přišla.
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(cut),
                Err(e) if is_cut(&e) => Ok(Some(
                    cut.unwrap_or_else(|| format!("Odpověď nejde přečíst: {e}")),
                )),
                Err(e) => Err(cut.unwrap_or_else(|| format!("Odpověď nejde přečíst: {e}"))),
            }
        };
    let cut = if target.https {
        let name = rustls::pki_types::ServerName::try_from(target.host.to_owned())
            .map_err(|_| "Neplatný název serveru pro TLS.".to_owned())?;
        let connection =
            rustls::ClientConnection::new(tls_config()?, name).map_err(|e| e.to_string())?;
        let mut stream = rustls::StreamOwned::new(connection, tcp);
        exchange(&mut stream, &mut raw)?
    } else {
        let mut stream = tcp;
        exchange(&mut stream, &mut raw)?
    };
    match cut {
        None => parse_response(&raw, max_body),
        // Server, který odpoví bez přečtení celého těla a hned zavře, spojení resetuje. Odpověď
        // přitom už dorazila; platí ale jen tehdy, když je z ní poznat, že je celá.
        Some(error) => match parse_response(&raw, max_body) {
            Ok(response) if response.has_known_end() => Ok(response),
            _ => Err(error),
        },
    }
}

/// Největší tělo, které se posílá jedním zápisem s hlavičkou.
const SMALL_BODY: usize = 64 * 1024;

/// Druhá strana spojení zavřela (reset, nebo zápis do zavřeného spojení).
fn is_cut(error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset};
    matches!(
        error.kind(),
        BrokenPipe | ConnectionAborted | ConnectionReset
    )
}

trait ReadWrite: Write {
    fn take_read(&mut self, limit: u64, out: &mut Vec<u8>) -> std::io::Result<()>;
}

impl<T: Read + Write> ReadWrite for T {
    fn take_read(&mut self, limit: u64, out: &mut Vec<u8>) -> std::io::Result<()> {
        self.take(limit).read_to_end(out).map(|_| ())
    }
}

/// Rozebere odpověď: stavový řádek, hlavičky a tělo (včetně `chunked`).
fn parse_response(raw: &[u8], max_body: usize) -> Result<Response, String> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Server neposlal úplnou odpověď.".to_owned())?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| "Odpověď serveru nemá stavový řádek.".to_owned())?;
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let find = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    let data = &raw[split + 4..];
    let body =
        if find("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
            dechunk(data, max_body)?
        } else if let Some(length) = find("content-length").and_then(|v| v.parse::<usize>().ok()) {
            if length > max_body {
                return Err("Odpověď serveru je příliš velká.".to_owned());
            }
            if data.len() < length {
                return Err("Odpověď serveru je zkrácená.".to_owned());
            }
            data[..length].to_vec()
        } else {
            data.to_vec()
        };
    if body.len() > max_body {
        return Err("Odpověď serveru je příliš velká.".to_owned());
    }
    Ok(Response {
        status,
        headers,
        body,
    })
}

fn dechunk(mut data: &[u8], max_body: usize) -> Result<Vec<u8>, String> {
    let bad = || "Odpověď serveru má poškozené bloky.".to_owned();
    let mut out = Vec::new();
    loop {
        let line_end = data.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
        let size_text = String::from_utf8_lossy(&data[..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| bad())?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        // Velikost bloku je cizí číslo: žádné přetečení, žádný blok větší než zbývá.
        let total = out.len().checked_add(size).ok_or_else(bad)?;
        if total > max_body {
            return Err("Odpověď serveru je příliš velká.".to_owned());
        }
        if size.checked_add(2).is_none_or(|needed| data.len() < needed) {
            return Err(bad());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls() {
        let t = parse_url("https://cloud.example.com/remote.php/dav").expect("platná");
        assert_eq!(
            (t.https, t.host, t.port, t.path),
            (true, "cloud.example.com", 443, "/remote.php/dav")
        );
        let t = parse_url("http://127.0.0.1:8080/dav/a%20b").expect("platná");
        assert_eq!(
            (t.https, t.host, t.port, t.path),
            (false, "127.0.0.1", 8080, "/dav/a%20b")
        );
        assert_eq!(parse_url("http://host").expect("platná").path, "/");
        for bad in ["ftp://x", "https://", "https://u@x/", "http://x:abc/"] {
            assert!(parse_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn parses_plain_and_chunked_responses() {
        let plain =
            b"HTTP/1.1 207 Multi-Status\r\nContent-Length: 5\r\nETag: \"x\"\r\n\r\nhello-ignored";
        let r = parse_response(plain, 100).expect("platná");
        assert_eq!(
            (r.status, r.body.as_slice(), r.header("etag")),
            (207, &b"hello"[..], Some("\"x\""))
        );
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;ext=1\r\nde\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked, 100).expect("platná").body, b"abcde");
        let until_close = b"HTTP/1.1 200 OK\r\n\r\nvse";
        assert_eq!(
            parse_response(until_close, 100).expect("platná").body,
            b"vse"
        );
    }

    #[test]
    fn broken_and_oversized_responses_are_refused() {
        assert!(
            parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nkratke", 100).is_err()
        );
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 500\r\n\r\n", 100).is_err());
        assert!(parse_response(b"nesmysl", 100).is_err());
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
                100
            )
            .is_err()
        );
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nab",
                100
            )
            .is_err()
        );
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nff\r\n",
                10
            )
            .is_err()
        );
    }

    /// Server, který přečte jen hlavičky, odpoví `answer` a zavře s nepřečteným tělem (reset).
    fn hasty_server(answer: &'static [u8], times: usize) -> std::net::SocketAddr {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port");
        let address = listener.local_addr().expect("adresa");
        std::thread::spawn(move || {
            for _ in 0..times {
                let (mut stream, _) = listener.accept().expect("spojení");
                let mut byte = [0u8; 1];
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n > 0) {
                    head.push(byte[0]);
                }
                let _ = stream.write_all(answer);
            }
        });
        address
    }

    #[test]
    fn an_answer_followed_by_a_reset_is_still_read() {
        let timeout = Duration::from_secs(5);
        let send = |address: std::net::SocketAddr, body: &[u8]| {
            let url = format!("http://{address}/chybi");
            request("PROPFIND", &url, &[], body, 1024, timeout)
        };
        let missing = b"HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\n\r\nnic\n";
        // Krátké tělo i tělo, které se do jednoho zápisu nevejde.
        for body in [vec![b'x'; 200], vec![b'x'; 4 * 1024 * 1024]] {
            let address = hasty_server(missing, 20);
            for round in 0..20 {
                let response = send(address, &body);
                assert_eq!(
                    response.as_ref().map(|r| r.status),
                    Ok(404),
                    "{} B, pokus {round}: {response:?}",
                    body.len()
                );
            }
        }
        // Bez známé délky nejde poznat, že je odpověď celá; zkrácená se neuzná nikdy.
        for unsure in [
            &b"HTTP/1.1 200 OK\r\n\r\ncast"[..],
            &b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\ncast"[..],
        ] {
            assert!(send(hasty_server(unsure, 1), &[b'x'; 200]).is_err());
        }
    }

    #[test]
    fn rejects_header_injection_and_bad_methods() {
        let t = Duration::from_secs(1);
        assert!(
            request(
                "GET",
                "http://127.0.0.1:1/",
                &[("X", "a\r\nEvil: 1".into())],
                b"",
                10,
                t
            )
            .is_err()
        );
        assert!(request("get", "http://127.0.0.1:1/", &[], b"", 10, t).is_err());
        assert!(request("GET", "http://127.0.0.1:1/a\r\nb", &[], b"", 10, t).is_err());
    }
}
