//! Klient WebDAV (Nextcloud, ownCloud a podobné): výpis (`PROPFIND`), stažení, nahrání, složky
//! (`MKCOL`) a mazání. Přihlášení je Basic (u Nextcloudu heslo aplikace). Přesměrování se nesledují,
//! aby údaje neodešly na jiný server.

use std::time::Duration;

use base64::Engine;

use crate::engine::{Remote, RemoteMeta};

const TIMEOUT: Duration = Duration::from_secs(60);
/// Ověření připojení: uživatel čeká u formuláře.
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
/// Největší stahovaný soubor.
const MAX_DOWNLOAD: u64 = 200 * 1024 * 1024;
const MAX_ENTRIES: usize = 200_000;
/// Největší přijatý výpis složky.
const MAX_LISTING: usize = 32 * 1024 * 1024;
const MAX_DEPTH: usize = 40;
const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:getetag/><d:getcontentlength/><d:resourcetype/></d:prop></d:propfind>"#;

/// Výsledek ověření připojení ([`WebDav::check`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Ok,
    /// Server odmítl uživatele nebo heslo (401, 403).
    BadLogin,
    /// Přihlášení prošlo, ale složka na serveru není (první synchronizace ji založí).
    MissingFolder,
    /// Se serverem se nepodařilo spojit; proč.
    Unreachable(String),
    /// Server odpověděl něčím jiným než WebDAV (přesměrování, chyba); popis.
    Unexpected(String),
}

/// Klient jedné složky na serveru.
pub struct WebDav {
    /// Adresa složky bez lomítka na konci.
    base: String,
    /// Cesta z adresy (např. `/remote.php/dav/files/jan/Vault`), bez lomítka na konci.
    base_path: String,
    auth: String,
    allow_http: bool,
}

impl std::fmt::Debug for WebDav {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebDav")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

fn encode_segment(segment: &str) -> String {
    let mut out = String::new();
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(Ok(byte)) = text.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16))
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn clean_etag(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_owned()
}

impl WebDav {
    /// `url` je adresa složky na serveru (`https://…`; `http://` jen s `allow_http`).
    pub fn new(url: &str, user: &str, password: &str, allow_http: bool) -> Result<Self, String> {
        let url = url.trim().trim_end_matches('/');
        let rest = if let Some(rest) = url.strip_prefix("https://") {
            rest
        } else if allow_http && let Some(rest) = url.strip_prefix("http://") {
            rest
        } else {
            return Err(
                "Adresa WebDAV musí začínat https:// (http:// jen s volbou sync.allow-http)."
                    .to_owned(),
            );
        };
        let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
        if host.is_empty() || host.contains('@') || url.contains(char::is_whitespace) {
            return Err("Adresa WebDAV není platná (bez přihlašovacích údajů a mezer).".to_owned());
        }
        if user.is_empty() || password.is_empty() {
            return Err("Chybí uživatel nebo heslo WebDAV v globálním nastavení.".to_owned());
        }
        let base_path = if path.is_empty() {
            String::new()
        } else {
            format!("/{}", path.trim_matches('/'))
        };
        Ok(Self {
            base: url.to_owned(),
            base_path,
            auth: format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"))
            ),
            allow_http,
        })
    }

    fn url(&self, relative: &str) -> String {
        let encoded: Vec<String> = relative
            .split('/')
            .filter(|s| !s.is_empty())
            .map(encode_segment)
            .collect();
        if encoded.is_empty() {
            format!("{}/", self.base)
        } else {
            format!("{}/{}", self.base, encoded.join("/"))
        }
    }

    fn status_error(status: u16) -> String {
        match status {
            401 | 403 => "Server odmítl přihlášení (zkontroluj uživatele a heslo).".to_owned(),
            404 => "Server vrátil 404 (nenalezeno).".to_owned(),
            300..=399 => "Server přesměrovává (zkontroluj adresu WebDAV).".to_owned(),
            507 => "Na serveru není místo (507).".to_owned(),
            other => format!("Server vrátil chybu {other}."),
        }
    }

    fn call(
        &self,
        method: &str,
        url: &str,
        depth: Option<&str>,
        body: &[u8],
        max_body: usize,
    ) -> Result<crate::http1::Response, String> {
        self.call_within(TIMEOUT, method, url, depth, body, max_body)
    }

    fn call_within(
        &self,
        timeout: Duration,
        method: &str,
        url: &str,
        depth: Option<&str>,
        body: &[u8],
        max_body: usize,
    ) -> Result<crate::http1::Response, String> {
        if !self.allow_http && !url.starts_with("https://") {
            return Err("Povolené jsou jen adresy https.".to_owned());
        }
        let mut headers = vec![("Authorization", self.auth.clone())];
        if let Some(depth) = depth {
            headers.push(("Depth", depth.to_owned()));
            headers.push(("Content-Type", "application/xml".to_owned()));
        }
        crate::http1::request(method, url, &headers, body, max_body, timeout)
            .map_err(|e| format!("Spojení s WebDAV se nezdařilo: {e}"))
    }

    /// `PROPFIND` s hloubkou 0 nebo 1; vrací stav a tělo.
    fn propfind(&self, relative: &str, depth: &str) -> Result<(u16, String), String> {
        let response = self.call(
            "PROPFIND",
            &self.url(relative),
            Some(depth),
            PROPFIND_BODY.as_bytes(),
            MAX_LISTING,
        )?;
        Ok((
            response.status,
            String::from_utf8_lossy(&response.body).into_owned(),
        ))
    }

    /// Ověří adresu a přihlášení jedním dotazem `PROPFIND` na složku; na server nic nezapíše.
    pub fn check(&self) -> Check {
        let response = self.call_within(
            CHECK_TIMEOUT,
            "PROPFIND",
            &self.url(""),
            Some("0"),
            PROPFIND_BODY.as_bytes(),
            MAX_LISTING,
        );
        match response.map(|r| r.status) {
            Err(error) => Check::Unreachable(error),
            Ok(207) => Check::Ok,
            Ok(401 | 403) => Check::BadLogin,
            Ok(404) => Check::MissingFolder,
            Ok(200 | 405 | 501) => {
                Check::Unexpected("Na téhle adrese server WebDAV neumí.".to_owned())
            }
            Ok(other) => Check::Unexpected(Self::status_error(other)),
        }
    }

    /// Vytvoří složku a všechny nadřazené (existující se přeskočí).
    fn mkcol_all(&self, directory: &str) -> Result<(), String> {
        let mut path = String::new();
        for segment in directory.split('/').filter(|s| !s.is_empty()) {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(segment);
            let status = self
                .call("MKCOL", &self.url(&path), None, b"", 4096)?
                .status;
            // 405 = už existuje.
            if !matches!(status, 200 | 201 | 405) {
                return Err(Self::status_error(status));
            }
        }
        Ok(())
    }

    /// Položky jedné složky: (relativní cesta, je složka, metadata).
    fn list_dir(&self, directory: &str) -> Result<Vec<(String, bool, RemoteMeta)>, String> {
        let (status, body) = self.propfind(directory, "1")?;
        if status == 404 {
            return Ok(Vec::new());
        }
        if status != 207 {
            return Err(Self::status_error(status));
        }
        parse_multistatus(&body, &self.base_path, directory)
    }

    /// Připraví vzdálenou složku (vytvoří, když chybí).
    pub fn ensure_root(&self) -> Result<(), String> {
        let (status, _) = self.propfind("", "0")?;
        match status {
            207 => Ok(()),
            404 => {
                let host = self
                    .base
                    .strip_suffix(&self.base_path)
                    .unwrap_or(&self.base);
                let mut url = host.to_owned();
                for segment in self.base_path.split('/').filter(|s| !s.is_empty()) {
                    url.push('/');
                    url.push_str(segment);
                    let status = self.call("MKCOL", &url, None, b"", 4096)?.status;
                    if !matches!(status, 200 | 201 | 405) {
                        return Err(Self::status_error(status));
                    }
                }
                Ok(())
            }
            other => Err(Self::status_error(other)),
        }
    }
}

/// Přečte odpověď `207 Multi-Status` na výpis složky `directory`.
fn parse_multistatus(
    body: &str,
    base_path: &str,
    directory: &str,
) -> Result<Vec<(String, bool, RemoteMeta)>, String> {
    let doc = roxmltree::Document::parse_with_options(
        body,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|_| "Odpověď serveru není platné XML.".to_owned())?;
    let name = |n: roxmltree::Node<'_, '_>| n.tag_name().name().to_owned();
    let child_text = |node: roxmltree::Node<'_, '_>, tag: &str| {
        node.descendants()
            .find(|n| n.is_element() && name(*n) == tag)
            .and_then(|n| n.text())
            .map(str::to_owned)
    };
    let dir = directory.trim_matches('/');
    let mut out = Vec::new();
    for response in doc
        .descendants()
        .filter(|n| n.is_element() && name(*n) == "response")
    {
        let Some(href) = child_text(response, "href") else {
            continue;
        };
        // Adresa může být absolutní (s hostitelem) nebo jen cesta.
        let path = match href.find("://") {
            Some(at) => href[at + 3..].find('/').map_or("", |s| &href[at + 3 + s..]),
            None => href.as_str(),
        };
        let decoded = decode(path);
        let Some(relative) = decoded.strip_prefix(base_path) else {
            continue;
        };
        let relative = relative.trim_matches('/').to_owned();
        if relative == dir {
            continue;
        }
        let is_dir = response
            .descendants()
            .any(|n| n.is_element() && name(n) == "collection");
        out.push((
            relative,
            is_dir,
            RemoteMeta {
                etag: clean_etag(&child_text(response, "getetag").unwrap_or_default()),
                size: child_text(response, "getcontentlength")
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0),
            },
        ));
    }
    Ok(out)
}

impl Remote for WebDav {
    fn list(&self) -> Result<std::collections::BTreeMap<String, RemoteMeta>, String> {
        self.ensure_root()?;
        let mut files = std::collections::BTreeMap::new();
        let mut queue = vec![(String::new(), 0usize)];
        while let Some((directory, depth)) = queue.pop() {
            if depth > MAX_DEPTH {
                return Err("Složky na serveru jsou zanořené příliš hluboko.".to_owned());
            }
            for (path, is_dir, meta) in self.list_dir(&directory)? {
                if is_dir {
                    queue.push((path, depth + 1));
                } else {
                    files.insert(path, meta);
                }
                if files.len() > MAX_ENTRIES {
                    return Err("Na serveru je příliš mnoho souborů.".to_owned());
                }
            }
        }
        Ok(files)
    }

    fn get(&self, path: &str) -> Result<Vec<u8>, String> {
        let response = self.call("GET", &self.url(path), None, b"", MAX_DOWNLOAD as usize)?;
        if response.status != 200 {
            return Err(Self::status_error(response.status));
        }
        Ok(response.body)
    }

    fn put(&self, path: &str, data: &[u8]) -> Result<String, String> {
        if let Some((parent, _)) = path.rsplit_once('/') {
            self.mkcol_all(parent)?;
        }
        let response = self.call("PUT", &self.url(path), None, data, 64 * 1024)?;
        if !matches!(response.status, 200 | 201 | 204) {
            return Err(Self::status_error(response.status));
        }
        let header = |name: &str| {
            response
                .header(name)
                .map(clean_etag)
                .filter(|e| !e.is_empty())
        };
        if let Some(etag) = header("etag").or_else(|| header("oc-etag")) {
            return Ok(etag);
        }
        // Server etag v odpovědi neposlal: zeptá se na něj.
        let (status, body) = self.propfind(path, "0")?;
        if status != 207 {
            return Err(Self::status_error(status));
        }
        parse_multistatus(&body, &self.base_path, "")?
            .into_iter()
            .find(|(p, _, _)| p == path.trim_matches('/'))
            .map(|(_, _, meta)| meta.etag)
            .filter(|e| !e.is_empty())
            .ok_or_else(|| "Server nevrátil etag nahraného souboru.".to_owned())
    }

    fn delete(&self, path: &str) -> Result<(), String> {
        let status = self
            .call("DELETE", &self.url(path), None, b"", 64 * 1024)?
            .status;
        match status {
            200 | 202 | 204 | 404 => Ok(()),
            other => Err(Self::status_error(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Tree = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

    fn etag_of(data: &[u8]) -> String {
        format!(
            "{:x}",
            data.len() * 31 + data.iter().map(|b| usize::from(*b)).sum::<usize>()
        )
    }

    fn entry(href: &str, dir: bool, etag: &str, size: usize) -> String {
        let kind = if dir {
            "<d:resourcetype><d:collection/></d:resourcetype>"
        } else {
            "<d:resourcetype/>"
        };
        format!(
            "<d:response><d:href>{href}</d:href><d:propstat><d:prop>{kind}<d:getetag>\"{etag}\"</d:getetag><d:getcontentlength>{size}</d:getcontentlength></d:prop></d:propstat></d:response>"
        )
    }

    /// Odpověď na `PROPFIND` pro cestu `relative` (soubor, složka, nebo nic).
    fn propfind_answer(files: &BTreeMap<String, Vec<u8>>, relative: &str) -> Option<String> {
        let mut xml = String::from(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">"#);
        if let Some(data) = files.get(relative) {
            xml.push_str(&entry(
                &format!(
                    "/dav/{}",
                    relative
                        .split('/')
                        .map(encode_segment)
                        .collect::<Vec<_>>()
                        .join("/")
                ),
                false,
                &etag_of(data),
                data.len(),
            ));
        } else {
            let prefix = if relative.is_empty() {
                String::new()
            } else {
                format!("{relative}/")
            };
            let exists = relative.is_empty() || files.keys().any(|k| k.starts_with(&prefix));
            if !exists {
                return None;
            }
            xml.push_str(&entry(&format!("/dav/{prefix}"), true, "d", 0));
            let mut seen = BTreeSet::new();
            for (key, data) in files {
                let Some(rest) = key.strip_prefix(&prefix) else {
                    continue;
                };
                let (name, nested) = rest
                    .split_once('/')
                    .map_or((rest, false), |(n, _)| (n, true));
                if name == ".dir" || !seen.insert(name.to_owned()) {
                    continue;
                }
                let href = format!("/dav/{prefix}{}", encode_segment(name));
                xml.push_str(&if nested {
                    entry(&format!("{href}/"), true, "d", 0)
                } else {
                    entry(&href, false, &etag_of(data), data.len())
                });
            }
        }
        xml.push_str("</d:multistatus>");
        Some(xml)
    }

    /// Nejmenší server WebDAV v paměti (kořen `/dav`), jedno spojení na požadavek.
    fn server() -> (String, Tree) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("port");
        let url = format!("http://{}/dav", listener.local_addr().expect("adresa"));
        let tree: Tree = Arc::new(Mutex::new(BTreeMap::new()));
        let shared = Arc::clone(&tree);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().expect("klon"));
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let (method, target) = (
                    parts.next().unwrap_or("").to_owned(),
                    parts.next().unwrap_or("").to_owned(),
                );
                let (mut length, mut authorized) = (0usize, false);
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) <= 2 {
                        break;
                    }
                    let lower = header.to_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap_or(0);
                    }
                    if lower.starts_with("authorization: basic") {
                        authorized = true;
                    }
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let relative = decode(target.strip_prefix("/dav").unwrap_or(&target))
                    .trim_matches('/')
                    .to_owned();
                let mut files = shared.lock().expect("zámek");
                let (status, headers, payload): (&str, &str, Vec<u8>) = if !authorized {
                    ("401 Unauthorized", "", Vec::new())
                } else {
                    match method.as_str() {
                        "PROPFIND" => match propfind_answer(&files, &relative) {
                            Some(xml) => (
                                "207 Multi-Status",
                                "Content-Type: application/xml\r\n",
                                xml.into_bytes(),
                            ),
                            None => ("404 Not Found", "", Vec::new()),
                        },
                        "GET" => match files.get(&relative) {
                            Some(data) => ("200 OK", "", data.clone()),
                            None => ("404 Not Found", "", Vec::new()),
                        },
                        "PUT" => {
                            files.insert(relative, body);
                            ("201 Created", "", Vec::new())
                        }
                        "MKCOL" => match files.entry(format!("{relative}/.dir")) {
                            std::collections::btree_map::Entry::Occupied(_) => {
                                ("405 Method Not Allowed", "", Vec::new())
                            }
                            std::collections::btree_map::Entry::Vacant(slot) => {
                                slot.insert(Vec::new());
                                ("201 Created", "", Vec::new())
                            }
                        },
                        "DELETE" => {
                            files.remove(&relative);
                            ("204 No Content", "", Vec::new())
                        }
                        _ => ("405 Method Not Allowed", "", Vec::new()),
                    }
                };
                let mut out = stream;
                let _ = write!(
                    out,
                    "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = out.write_all(&payload);
            }
        });
        (url, tree)
    }

    #[test]
    fn talks_to_a_webdav_server() {
        let (url, tree) = server();
        let dav = WebDav::new(&url, "jan", "heslo", true).expect("platné");
        // Prázdný server: výpis nic nevrátí.
        assert!(dav.list().expect("výpis").is_empty());

        let etag = dav
            .put("Projekty/Nový plán.md", "obsah č.1".as_bytes())
            .expect("nahráno");
        assert!(!etag.is_empty());
        dav.put("a.md", b"A").expect("nahráno");
        assert_eq!(
            dav.get("Projekty/Nový plán.md").expect("staženo"),
            "obsah č.1".as_bytes()
        );

        let files = dav.list().expect("výpis");
        assert_eq!(
            files.keys().map(String::as_str).collect::<Vec<_>>(),
            ["Projekty/Nový plán.md", "a.md"]
        );
        assert_eq!(files["a.md"].size, 1);
        assert!(!files["a.md"].etag.is_empty());

        // Změna obsahu změní etag.
        let again = dav.put("a.md", b"AAA").expect("nahráno");
        assert_ne!(again, files["a.md"].etag);

        dav.delete("a.md").expect("smazáno");
        dav.delete("a.md").expect("druhé mazání je v pořádku");
        assert!(dav.get("a.md").is_err());
        assert!(
            tree.lock()
                .expect("zámek")
                .contains_key("Projekty/Nový plán.md")
        );
    }

    #[test]
    fn a_check_tells_what_is_wrong_and_writes_nothing() {
        let (url, tree) = server();
        let check = |url: &str| {
            WebDav::new(url, "user", "heslo", true)
                .expect("platné")
                .check()
        };
        assert_eq!(check(&url), Check::Ok);
        assert_eq!(check(&format!("{url}/chybi")), Check::MissingFolder);
        assert!(tree.lock().expect("zámek").is_empty(), "nic se nezakládá");
        assert!(matches!(
            check("http://127.0.0.1:1/dav"),
            Check::Unreachable(_)
        ));
        for (status, expected) in [
            ("401 Unauthorized", Check::BadLogin),
            ("403 Forbidden", Check::BadLogin),
        ] {
            assert_eq!(check(&answering(status)), expected);
        }
        for status in ["200 OK", "302 Found", "500 Error"] {
            assert!(matches!(check(&answering(status)), Check::Unexpected(_)));
        }
    }

    /// Server, který na jeden požadavek odpoví daným stavem.
    fn answering(status: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("port");
        let url = format!("http://{}/dav", listener.local_addr().expect("adresa"));
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("spojení");
            let mut reader = BufReader::new(stream.try_clone().expect("klon"));
            let mut length = 0;
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 2 {
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            let _ = reader.read_exact(&mut vec![0u8; length]);
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
        });
        url
    }

    #[test]
    fn rejects_bad_urls_and_unreachable_servers() {
        assert!(WebDav::new("http://x.cz/dav", "a", "b", false).is_err());
        assert!(WebDav::new("ftp://x.cz", "a", "b", true).is_err());
        assert!(WebDav::new("https://u:p@x.cz", "a", "b", false).is_err());
        assert!(WebDav::new("https://x.cz/a b", "a", "b", false).is_err());
        assert!(WebDav::new("https://x.cz", "", "b", false).is_err());
        let (url, _) = server();
        let dav = WebDav::new(&url, "jan", "heslo", true).expect("platné");
        assert!(dav.get("neexistuje").is_err());
        let closed = WebDav::new("http://127.0.0.1:1/dav", "a", "b", true).expect("platné");
        assert!(closed.list().is_err());
    }

    #[test]
    fn parses_multistatus_with_absolute_hrefs_and_encoded_names() {
        let xml = r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">
          <d:response><d:href>https://cloud.example.com/remote.php/dav/files/jan/Vault/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response>
          <d:response><d:href>/remote.php/dav/files/jan/Vault/N%C3%A1pady%20a.md</d:href><d:propstat><d:prop><d:getetag>"abc123"</d:getetag><d:getcontentlength>42</d:getcontentlength><d:resourcetype/></d:prop></d:propstat></d:response>
          <d:response><d:href>/remote.php/dav/files/jan/Vault/Slo%C5%BEka/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response>
          <d:response><d:href>/jine/umisteni</d:href></d:response></d:multistatus>"#;
        let items = parse_multistatus(xml, "/remote.php/dav/files/jan/Vault", "").expect("platné");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, "Nápady a.md");
        assert!(!items[0].1);
        assert_eq!((items[0].2.etag.as_str(), items[0].2.size), ("abc123", 42));
        assert_eq!((items[1].0.as_str(), items[1].1), ("Složka", true));
        assert!(parse_multistatus("<nejxml", "", "").is_err());
    }

    #[test]
    fn etags_are_normalised() {
        assert_eq!(clean_etag("W/\"x1\""), "x1");
        assert_eq!(clean_etag(" \"y\" "), "y");
    }
}
