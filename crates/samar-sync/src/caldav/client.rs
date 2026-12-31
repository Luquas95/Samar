//! Klient CalDAV (RFC 4791) pro jednu kolekci: zjištění kolekcí s úkoly, výpis změn přes
//! `sync-collection` (RFC 6578) s náhradou výpisem všech `ETag`, hromadné stažení položek,
//! nahrání s podmínkou `If-Match` / `If-None-Match` a smazání.

use std::time::Duration;

use base64::Engine as _;

use crate::http1::{self, Response};

const TIMEOUT: Duration = Duration::from_secs(60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
/// Nejvíc bajtů jedné odpovědi (výpis kolekce nebo dávka položek).
const MAX_ANSWER: usize = 32 * 1024 * 1024;
/// Nejvíc položek, které kolekce smí mít.
const MAX_ITEMS: usize = 50_000;
/// Nejvíc uzlů XML v jedné odpovědi.
const MAX_NODES: u32 = 4_000_000;
/// Kolik položek se stahuje jedním dotazem.
const BATCH: usize = 50;
const XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>"#;
const NAMESPACES: &str = r#"xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav""#;

/// Položka ve výpisu kolekce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Cesta položky na serveru tak, jak ji server vrátil.
    pub href: String,
    pub etag: String,
}

/// Co se v kolekci změnilo od minulého výpisu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changes {
    /// Značka pro příští výpis; `None`, když server `sync-collection` neumí.
    pub token: Option<String>,
    pub changed: Vec<Listed>,
    /// Položky smazané na serveru (jen u přírůstkového výpisu).
    pub removed: Vec<String>,
    /// Výpis obsahuje celou kolekci; co v něm chybí, na serveru není.
    pub full: bool,
}

/// Stažená položka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub href: String,
    pub etag: String,
    pub data: String,
}

/// Podmínka zápisu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition<'a> {
    /// Položka na serveru ještě nesmí být.
    New,
    /// Položka musí mít tento `ETag`.
    Unchanged(&'a str),
}

/// Výsledek zápisu nebo smazání.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Provedeno; `ETag` nové verze, pokud ho server poslal.
    Done(Option<String>),
    /// Položka se na serveru mezitím změnila (nebo už existuje).
    Conflict,
}

/// Kolekce na serveru, kterou synchronizace používá. Testy mají dvojníka v paměti.
pub trait Calendar {
    /// Stálé označení kolekce; při změně se stav synchronizace zahodí.
    fn id(&self) -> String;
    fn changes(&self, token: Option<&str>) -> Result<Changes, String>;
    fn fetch(&self, hrefs: &[String]) -> Result<Vec<Fetched>, String>;
    /// Cesta pro novou položku s daným `UID`.
    fn href_for(&self, uid: &str) -> String;
    fn put(&self, href: &str, data: &str, condition: Condition<'_>) -> Result<Outcome, String>;
    fn delete(&self, href: &str, etag: &str) -> Result<Outcome, String>;
}

/// Kolekce nabídnutá při nastavování.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    /// Celá adresa kolekce.
    pub url: String,
    pub name: String,
}

/// Výsledek ověření připojení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Ok,
    BadLogin,
    /// Adresa existuje, ale není to kolekce pro úkoly.
    NotTasks,
    Missing,
    Unreachable(String),
    Unexpected(String),
}

/// Klient jedné kolekce.
pub struct CalDav {
    /// `https://server[:port]`.
    origin: String,
    /// Cesta kolekce s lomítkem na konci.
    path: String,
    auth: String,
    allow_http: bool,
}

impl std::fmt::Debug for CalDav {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CalDav")
            .field("origin", &self.origin)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

fn clean_etag(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_owned()
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn status_error(status: u16) -> String {
    match status {
        401 => "Server odmítl přihlášení (zkontroluj uživatele a heslo).".to_owned(),
        403 => "Na tuhle adresu server nedovolí zapisovat. Vyber kalendář v Upravit připojení."
            .to_owned(),
        404 => "Kalendář na serveru není (404).".to_owned(),
        300..=399 => "Server přesměrovává (zkontroluj adresu kalendáře).".to_owned(),
        507 => "Na serveru není místo (507).".to_owned(),
        other => format!("Server vrátil chybu {other}."),
    }
}

/// Rozdělí adresu na `schéma://server` a cestu.
fn split_url(url: &str, allow_http: bool) -> Result<(String, String), String> {
    let url = url.trim();
    let scheme = if url.starts_with("https://") {
        "https://"
    } else if allow_http && url.starts_with("http://") {
        "http://"
    } else {
        return Err("Adresa kalendáře musí začínat https://.".to_owned());
    };
    let rest = &url[scheme.len()..];
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    if host.is_empty() || host.contains('@') || url.contains(char::is_whitespace) {
        return Err("Adresa kalendáře není platná (bez přihlašovacích údajů a mezer).".to_owned());
    }
    Ok((format!("{scheme}{host}"), format!("/{path}")))
}

/// Cesta z `href` (server ji může poslat i s hostitelem); `None`, když míří na jiný server.
fn href_path(href: &str, origin: &str) -> Option<String> {
    let href = href.trim();
    match href.find("://") {
        Some(_) => href
            .strip_prefix(origin)
            .filter(|rest| rest.starts_with('/'))
            .map(str::to_owned),
        None => href.starts_with('/').then(|| href.to_owned()),
    }
}

fn document(body: &str) -> Result<roxmltree::Document<'_>, String> {
    roxmltree::Document::parse_with_options(
        body,
        // Odpovědi CalDAV definici typu dokumentu nepotřebují; bez ní nejde odpověď nafouknout
        // entitami. Počet uzlů omezuje paměť u velké odpovědi.
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_NODES,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|_| "Odpověď serveru není platné XML.".to_owned())
}

fn named<'a, 'i>(
    node: roxmltree::Node<'a, 'i>,
    tag: &'static str,
) -> impl Iterator<Item = roxmltree::Node<'a, 'i>> {
    node.descendants()
        .filter(move |n| n.is_element() && n.tag_name().name() == tag)
}

fn text_of(node: roxmltree::Node<'_, '_>, tag: &'static str) -> Option<String> {
    let found = named(node, tag).next()?;
    let text: String = found
        .descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect();
    Some(text)
}

/// Jedna odpověď z `multistatus`.
struct Entry {
    path: String,
    etag: String,
    data: Option<String>,
    gone: bool,
}

/// Odpovědi z `multistatus` a značka `sync-token`. Položky mimo `origin` se přeskočí.
fn parse_multistatus(body: &str, origin: &str) -> Result<(Vec<Entry>, Option<String>), String> {
    let doc = document(body)?;
    let root = doc.root_element();
    let token = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "sync-token")
        .and_then(|n| n.text())
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty());
    let mut entries = Vec::new();
    // Jen přímé potomky kořene: vnořená odpověď se nepočítá dvakrát.
    for response in root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "response")
    {
        let Some(path) = text_of(response, "href").and_then(|h| href_path(&h, origin)) else {
            continue;
        };
        // Stav přímo u odpovědi (ne u `propstat`) říká, že položka zmizela.
        let gone = response
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "status")
            .and_then(|n| n.text())
            .is_some_and(|s| s.contains(" 404"));
        entries.push(Entry {
            path,
            etag: clean_etag(&text_of(response, "getetag").unwrap_or_default()),
            data: text_of(response, "calendar-data"),
            gone,
        });
        if entries.len() > MAX_ITEMS {
            return Err("Kalendář má příliš mnoho položek.".to_owned());
        }
    }
    Ok((entries, token))
}

impl CalDav {
    /// `url` je adresa kolekce (`https://…`; `http://` jen s `allow_http`).
    pub fn new(url: &str, user: &str, password: &str, allow_http: bool) -> Result<Self, String> {
        let (origin, path) = split_url(url, allow_http)?;
        if user.is_empty() || password.is_empty() {
            return Err("Chybí uživatel nebo heslo kalendáře.".to_owned());
        }
        Ok(Self {
            origin,
            path: format!("{}/", path.trim_end_matches('/')),
            auth: format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"))
            ),
            allow_http,
        })
    }

    fn call(
        &self,
        timeout: Duration,
        method: &str,
        path: &str,
        extra: &[(&str, String)],
        body: &[u8],
    ) -> Result<Response, String> {
        let url = format!("{}{path}", self.origin);
        if !self.allow_http && !url.starts_with("https://") {
            return Err("Povolené jsou jen adresy https.".to_owned());
        }
        let mut headers = vec![("Authorization", self.auth.clone())];
        headers.extend(extra.iter().cloned());
        http1::request(method, &url, &headers, body, MAX_ANSWER, timeout)
            .map_err(|e| format!("Spojení s kalendářem se nezdařilo: {e}"))
    }

    fn xml(&self, method: &str, path: &str, depth: &str, body: &str) -> Result<Response, String> {
        self.xml_within(TIMEOUT, method, path, depth, body)
    }

    fn xml_within(
        &self,
        timeout: Duration,
        method: &str,
        path: &str,
        depth: &str,
        body: &str,
    ) -> Result<Response, String> {
        let headers = [
            ("Depth", depth.to_owned()),
            ("Content-Type", "application/xml; charset=utf-8".to_owned()),
        ];
        self.call(timeout, method, path, &headers, body.as_bytes())
    }

    /// Položka patří do této kolekce (a není to kolekce sama).
    fn inside(&self, path: &str) -> bool {
        path.len() > self.path.len() && path.starts_with(&self.path) && !path.contains("..")
    }

    fn props(&self, timeout: Duration, path: &str, depth: &str) -> Result<Response, String> {
        let body = format!(
            "{XML}<d:propfind {NAMESPACES}><d:prop><d:resourcetype/><d:displayname/>\
             <d:current-user-principal/><c:calendar-home-set/>\
             <c:supported-calendar-component-set/></d:prop></d:propfind>"
        );
        self.xml_within(timeout, "PROPFIND", path, depth, &body)
    }

    /// Ověří adresu a přihlášení jedním dotazem; na server nic nezapíše.
    pub fn check(&self) -> Check {
        let response = match self.props(CHECK_TIMEOUT, &self.path, "0") {
            Ok(response) => response,
            Err(error) => return Check::Unreachable(error),
        };
        match response.status {
            207 => {
                let body = String::from_utf8_lossy(&response.body);
                match collections(&body, &self.origin) {
                    Ok(found) if !found.is_empty() => Check::Ok,
                    Ok(_) => Check::NotTasks,
                    Err(error) => Check::Unexpected(error),
                }
            }
            401 | 403 => Check::BadLogin,
            404 => Check::Missing,
            200 | 405 | 501 => Check::Unexpected("Na téhle adrese server CalDAV neumí.".to_owned()),
            other => Check::Unexpected(status_error(other)),
        }
    }

    /// Kolekce s úkoly, které uživatel na serveru má. `url` je adresa serveru, účtu nebo přímo
    /// kolekce; hledá se přes `current-user-principal` a `calendar-home-set`.
    pub fn discover(
        url: &str,
        user: &str,
        password: &str,
        allow_http: bool,
    ) -> Result<Vec<Collection>, String> {
        let client = Self::new(url, user, password, allow_http)?;
        let ask = |path: &str, depth: &str| -> Result<String, String> {
            let response = client.props(CHECK_TIMEOUT, path, depth)?;
            match response.status {
                207 => Ok(String::from_utf8_lossy(&response.body).into_owned()),
                other => Err(status_error(other)),
            }
        };
        let first = ask(&client.path, "0")?;
        // Adresa může být přímo kalendář. I tak se hledá v celém účtu, aby šlo vybrat jiný;
        // samotný kalendář z adresy se vrátí, jen když účet dohledat nejde.
        let direct = collections(&first, &client.origin)?;
        let follow = |body: &str, tag: &'static str| -> Result<Option<String>, String> {
            let doc = document(body)?;
            Ok(named(doc.root_element(), tag)
                .next()
                .and_then(|n| text_of(n, "href"))
                .and_then(|h| href_path(&h, &client.origin)))
        };
        let home = match follow(&first, "calendar-home-set")? {
            Some(home) => Some(home),
            None => match follow(&first, "current-user-principal")? {
                Some(principal) => {
                    let home = ask(&principal, "0")
                        .and_then(|body| follow(&body, "calendar-home-set"))
                        .and_then(|home| home.ok_or("Účet na serveru nemá kalendáře.".to_owned()));
                    match home {
                        Ok(home) => Some(home),
                        Err(error) if direct.is_empty() => return Err(error),
                        Err(_) => None,
                    }
                }
                // Adresa může být přímo složka s kalendáři.
                None if direct.is_empty() => Some(client.path.clone()),
                None => None,
            },
        };
        let Some(home) = home else {
            return Ok(direct);
        };
        let listed = ask(&home, "1").and_then(|body| collections(&body, &client.origin));
        let mut found = match listed {
            Ok(found) => found,
            Err(_) if !direct.is_empty() => return Ok(direct),
            Err(error) => return Err(error),
        };
        // Kalendář z adresy v seznamu nesmí chybět, i kdyby ležel mimo složku účtu.
        for calendar in direct.into_iter().rev() {
            if !found.iter().any(|other| other.url == calendar.url) {
                found.insert(0, calendar);
            }
        }
        if found.is_empty() {
            return Err("Na serveru není žádný kalendář pro úkoly.".to_owned());
        }
        Ok(found)
    }

    fn report(&self, body: &str) -> Result<Response, String> {
        self.xml("REPORT", &self.path, "1", body)
    }

    /// Výpis všech položek s úkoly a jejich `ETag` (pro servery bez `sync-collection`).
    fn list_all(&self) -> Result<Changes, String> {
        let body = format!(
            "{XML}<c:calendar-query {NAMESPACES}><d:prop><d:getetag/></d:prop><c:filter>\
             <c:comp-filter name=\"VCALENDAR\"><c:comp-filter name=\"VTODO\"/></c:comp-filter>\
             </c:filter></c:calendar-query>"
        );
        let response = self.report(&body)?;
        if response.status != 207 {
            return Err(status_error(response.status));
        }
        let (entries, _) =
            parse_multistatus(&String::from_utf8_lossy(&response.body), &self.origin)?;
        Ok(Changes {
            token: None,
            changed: entries
                .into_iter()
                .filter(|e| !e.gone && self.inside(&e.path))
                .map(|e| Listed {
                    href: e.path,
                    etag: e.etag,
                })
                .collect(),
            removed: Vec::new(),
            full: true,
        })
    }
}

/// Kolekce s úkoly z odpovědi `PROPFIND`.
fn collections(body: &str, origin: &str) -> Result<Vec<Collection>, String> {
    let doc = document(body)?;
    let mut out = Vec::new();
    for response in named(doc.root_element(), "response") {
        let is_calendar =
            named(response, "resourcetype").any(|kind| named(kind, "calendar").next().is_some());
        let components: Vec<String> = named(response, "comp")
            .filter_map(|n| n.attribute("name"))
            .map(str::to_ascii_uppercase)
            .collect();
        // Server, který součásti neuvádí, přijímá všechny.
        let todos = components.is_empty() || components.iter().any(|c| c == "VTODO");
        let Some(path) = text_of(response, "href").and_then(|h| href_path(&h, origin)) else {
            continue;
        };
        if is_calendar && todos {
            let name = text_of(response, "displayname")
                .map(|n| n.trim().to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| {
                    path.trim_matches('/')
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .to_owned()
                });
            out.push(Collection {
                url: format!("{origin}{path}"),
                name,
            });
        }
    }
    Ok(out)
}

impl Calendar for CalDav {
    fn id(&self) -> String {
        format!("{}{}", self.origin, self.path)
    }

    fn changes(&self, token: Option<&str>) -> Result<Changes, String> {
        let body = format!(
            "{XML}<d:sync-collection {NAMESPACES}><d:sync-token>{}</d:sync-token>\
             <d:sync-level>1</d:sync-level><d:prop><d:getetag/></d:prop></d:sync-collection>",
            xml_escape(token.unwrap_or_default())
        );
        let response = self.report(&body)?;
        match response.status {
            207 => {}
            401 => return Err(status_error(401)),
            // Značka už neplatí: celý výpis od začátku.
            _ if token.is_some() => return self.changes(None),
            // Server `sync-collection` neumí.
            _ => return self.list_all(),
        }
        let (entries, new_token) =
            parse_multistatus(&String::from_utf8_lossy(&response.body), &self.origin)?;
        if new_token.is_none() {
            return self.list_all();
        }
        let mut changes = Changes {
            token: new_token,
            full: token.is_none(),
            ..Changes::default()
        };
        for entry in entries {
            if !self.inside(&entry.path) || entry.path.ends_with('/') {
                continue;
            }
            if entry.gone {
                changes.removed.push(entry.path);
            } else {
                changes.changed.push(Listed {
                    href: entry.path,
                    etag: entry.etag,
                });
            }
        }
        Ok(changes)
    }

    fn fetch(&self, hrefs: &[String]) -> Result<Vec<Fetched>, String> {
        let mut out = Vec::new();
        for batch in hrefs.chunks(BATCH) {
            let list: String = batch
                .iter()
                .filter(|h| self.inside(h))
                .map(|h| format!("<d:href>{}</d:href>", xml_escape(h)))
                .collect();
            if list.is_empty() {
                continue;
            }
            let body = format!(
                "{XML}<c:calendar-multiget {NAMESPACES}><d:prop><d:getetag/><c:calendar-data/>\
                 </d:prop>{list}</c:calendar-multiget>"
            );
            let response = self.report(&body)?;
            if response.status != 207 {
                return Err(status_error(response.status));
            }
            let (entries, _) =
                parse_multistatus(&String::from_utf8_lossy(&response.body), &self.origin)?;
            out.extend(entries.into_iter().filter_map(|e| {
                let data = e.data.filter(|_| !e.gone && self.inside(&e.path))?;
                Some(Fetched {
                    href: e.path,
                    etag: e.etag,
                    data,
                })
            }));
        }
        Ok(out)
    }

    fn href_for(&self, uid: &str) -> String {
        let name: String = uid
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        format!("{}{name}.ics", self.path)
    }

    fn put(&self, href: &str, data: &str, condition: Condition<'_>) -> Result<Outcome, String> {
        if !self.inside(href) {
            return Err("Položka nepatří do nastaveného kalendáře.".to_owned());
        }
        let precondition = match condition {
            Condition::New => ("If-None-Match", "*".to_owned()),
            Condition::Unchanged(etag) => ("If-Match", format!("\"{etag}\"")),
        };
        let headers = [
            ("Content-Type", "text/calendar; charset=utf-8".to_owned()),
            precondition,
        ];
        let response = self.call(TIMEOUT, "PUT", href, &headers, data.as_bytes())?;
        match response.status {
            200 | 201 | 204 => Ok(Outcome::Done(
                response
                    .header("etag")
                    .map(clean_etag)
                    .filter(|e| !e.is_empty()),
            )),
            412 => Ok(Outcome::Conflict),
            other => Err(status_error(other)),
        }
    }

    fn delete(&self, href: &str, etag: &str) -> Result<Outcome, String> {
        if !self.inside(href) {
            return Err("Položka nepatří do nastaveného kalendáře.".to_owned());
        }
        let headers = [("If-Match", format!("\"{etag}\""))];
        let response = self.call(TIMEOUT, "DELETE", href, &headers, &[])?;
        match response.status {
            200 | 204 | 404 => Ok(Outcome::Done(None)),
            412 => Ok(Outcome::Conflict),
            other => Err(status_error(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Položky kolekce: cesta → (verze, obsah).
    type Items = Arc<Mutex<BTreeMap<String, (u32, String)>>>;

    const HOME: &str = "/dav/calendars/user/";
    const TASKS: &str = "/dav/calendars/user/ukoly/";
    const WORK: &str = "/dav/calendars/user/prace/";
    const ALONE: &str = "/jine/ukoly/";

    fn multistatus(inner: &str) -> String {
        format!("{XML}<d:multistatus {NAMESPACES}>{inner}</d:multistatus>")
    }

    fn calendar_entry(path: &str, name: &str, component: &str) -> String {
        format!(
            "<d:response><d:href>{path}</d:href><d:propstat><d:prop><d:resourcetype>\
             <d:collection/><c:calendar/></d:resourcetype><d:displayname>{name}</d:displayname>\
             <c:supported-calendar-component-set><c:comp name=\"{component}\"/>\
             </c:supported-calendar-component-set></d:prop>\
             <d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
        )
    }

    fn propfind(path: &str, depth: &str) -> Option<String> {
        Some(multistatus(&match (path, depth) {
            ("/dav/", _) => "<d:response><d:href>/dav/</d:href><d:propstat><d:prop>\
                 <d:resourcetype><d:collection/></d:resourcetype><d:current-user-principal>\
                 <d:href>/dav/principals/user/</d:href></d:current-user-principal></d:prop>\
                 <d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
                .to_owned(),
            ("/dav/principals/user/", _) => format!(
                "<d:response><d:href>/dav/principals/user/</d:href><d:propstat><d:prop>\
                 <c:calendar-home-set><d:href>{HOME}</d:href></c:calendar-home-set></d:prop>\
                 <d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
            ),
            (HOME, "1") => {
                format!(
                    "<d:response><d:href>{HOME}</d:href><d:propstat><d:prop><d:resourcetype>\
                 <d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status>\
                 </d:propstat></d:response>{}{}",
                    calendar_entry(TASKS, "\u{da}koly", "VTODO"),
                    calendar_entry("/dav/calendars/user/osobni/", "Osobn\u{ed}", "VEVENT"),
                ) + &calendar_entry(WORK, "Pr\u{e1}ce", "VTODO")
            }
            (HOME, _) => format!(
                "<d:response><d:href>{HOME}</d:href><d:propstat><d:prop><d:resourcetype>\
                 <d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status>\
                 </d:propstat></d:response>"
            ),
            // Kalendář říká i to, komu patří, jako skutečné servery.
            (TASKS, _) => calendar_entry(TASKS, "\u{da}koly", "VTODO").replace(
                "<d:prop>",
                "<d:prop><d:current-user-principal><d:href>/dav/principals/user/</d:href>\
                 </d:current-user-principal>",
            ),
            // Kalendář, ze kterého se k účtu dojít nedá.
            (ALONE, _) => calendar_entry(ALONE, "Sd\u{ed}len\u{fd}", "VTODO"),
            ("/dav/calendars/user/osobni/", _) => {
                calendar_entry("/dav/calendars/user/osobni/", "Osobn\u{ed}", "VEVENT")
            }
            _ => return None,
        }))
    }

    fn report(items: &BTreeMap<String, (u32, String)>, body: &str, sync: bool) -> (u16, String) {
        let entry = |path: &str, version: u32, data: Option<&str>| {
            let data = data.map_or_else(String::new, |d| {
                format!("<c:calendar-data>{}</c:calendar-data>", xml_escape(d))
            });
            format!(
                "<d:response><d:href>{path}</d:href><d:propstat><d:prop>\
                 <d:getetag>\"v{version}\"</d:getetag>{data}</d:prop>\
                 <d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
            )
        };
        if body.contains("sync-collection") {
            if !sync {
                return (501, String::new());
            }
            if body.contains("<d:sync-token>stary</d:sync-token>") {
                return (403, String::new());
            }
            let mut inner: String = items.iter().map(|(p, (v, _))| entry(p, *v, None)).collect();
            if body.contains("<d:sync-token>t1</d:sync-token>") {
                inner = format!(
                    "<d:response><d:href>{TASKS}smazane.ics</d:href>\
                     <d:status>HTTP/1.1 404 Not Found</d:status></d:response>"
                );
            }
            inner.push_str("<d:sync-token>t1</d:sync-token>");
            (207, multistatus(&inner))
        } else if body.contains("calendar-multiget") {
            let inner: String = items
                .iter()
                .filter(|(p, _)| body.contains(&format!("<d:href>{p}</d:href>")))
                .map(|(p, (v, d))| entry(p, *v, Some(d)))
                .collect();
            (207, multistatus(&inner))
        } else {
            let inner: String = items.iter().map(|(p, (v, _))| entry(p, *v, None)).collect();
            (207, multistatus(&inner))
        }
    }

    /// Malý server CalDAV; `sync` říká, jestli umí `sync-collection`.
    fn server(sync: bool) -> (String, Items) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let items: Items = Arc::new(Mutex::new(BTreeMap::new()));
        let shared = Arc::clone(&items);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or("").to_owned();
                let path = parts.next().unwrap_or("").to_owned();
                let mut headers = BTreeMap::new();
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) <= 2 {
                        break;
                    }
                    if let Some((key, value)) = header.split_once(':') {
                        headers.insert(key.to_ascii_lowercase(), value.trim().to_owned());
                    }
                }
                let length = headers
                    .get("content-length")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let body = String::from_utf8_lossy(&body).into_owned();
                let depth = headers.get("depth").cloned().unwrap_or_default();
                let mut items = shared.lock().unwrap();
                let current = items.get(&path).map(|(v, _)| format!("\"v{v}\""));
                let mut etag = String::new();
                let (status, payload) = if !headers.contains_key("authorization") {
                    (401, String::new())
                } else {
                    match method.as_str() {
                        "PROPFIND" => {
                            propfind(&path, &depth).map_or((404, String::new()), |x| (207, x))
                        }
                        "REPORT" => report(&items, &body, sync),
                        "PUT" => {
                            let fresh = headers.get("if-none-match").is_some_and(|v| v == "*");
                            let matches = headers.get("if-match") == current.as_ref();
                            if (fresh && current.is_some()) || (!fresh && !matches) {
                                (412, String::new())
                            } else {
                                let version = items.get(&path).map_or(1, |(v, _)| v + 1);
                                items.insert(path.clone(), (version, body));
                                etag = format!("ETag: \"v{version}\"\r\n");
                                (if version == 1 { 201 } else { 204 }, String::new())
                            }
                        }
                        "DELETE" => match &current {
                            None => (404, String::new()),
                            Some(_) if headers.get("if-match") != current.as_ref() => {
                                (412, String::new())
                            }
                            Some(_) => {
                                items.remove(&path);
                                (204, String::new())
                            }
                        },
                        _ => (405, String::new()),
                    }
                };
                let mut out = stream;
                let _ = write!(
                    out,
                    "HTTP/1.1 {status} X\r\n{etag}Content-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
            }
        });
        (origin, items)
    }

    fn client(origin: &str) -> CalDav {
        CalDav::new(&format!("{origin}{TASKS}"), "user", "heslo", true).unwrap()
    }

    const ITEM: &str = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:a1\r\nSUMMARY:A & <B>\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";

    #[test]
    fn collections_with_tasks_are_found_from_the_server_address() {
        let (origin, _) = server(true);
        let calendar = |path: &str, name: &str| Collection {
            url: format!("{origin}{path}"),
            name: name.to_owned(),
        };
        let expected = vec![calendar(TASKS, "\u{da}koly"), calendar(WORK, "Pr\u{e1}ce")];
        // I z adresy jednoho kalendáře se najdou všechny kalendáře účtu.
        for start in ["/dav/", "/dav/principals/user/", HOME, TASKS] {
            let found = CalDav::discover(&format!("{origin}{start}"), "user", "heslo", true);
            assert_eq!(found.as_ref(), Ok(&expected), "{start}");
        }
        // Kalendář, od kterého se k účtu dojít nedá, se vrátí sám.
        let alone = CalDav::discover(&format!("{origin}{ALONE}"), "user", "heslo", true);
        assert_eq!(alone, Ok(vec![calendar(ALONE, "Sd\u{ed}len\u{fd}")]));
        let none = CalDav::discover(
            &format!("{origin}/dav/calendars/user/osobni/"),
            "user",
            "heslo",
            true,
        );
        assert!(none.is_err());
    }

    #[test]
    fn a_check_tells_a_task_collection_from_other_addresses() {
        let (origin, _) = server(true);
        let at = |path: &str| {
            CalDav::new(&format!("{origin}{path}"), "user", "heslo", true)
                .unwrap()
                .check()
        };
        assert_eq!(at(TASKS), Check::Ok);
        assert_eq!(at("/dav/calendars/user/osobni/"), Check::NotTasks);
        assert_eq!(at("/dav/"), Check::NotTasks);
        assert_eq!(at("/dav/neni/"), Check::Missing);
        assert!(matches!(
            CalDav::new("http://127.0.0.1:1/x/", "user", "heslo", true)
                .unwrap()
                .check(),
            Check::Unreachable(_)
        ));
    }

    #[test]
    fn items_are_stored_listed_fetched_and_deleted_with_preconditions() {
        let (origin, items) = server(true);
        let calendar = client(&origin);
        let href = calendar.href_for("a1/../x");
        assert_eq!(href, format!("{TASKS}a1x.ics"));

        assert_eq!(
            calendar.put(&href, ITEM, Condition::New),
            Ok(Outcome::Done(Some("v1".to_owned())))
        );
        assert_eq!(
            calendar.put(&href, ITEM, Condition::New),
            Ok(Outcome::Conflict)
        );
        assert_eq!(
            calendar.put(&href, ITEM, Condition::Unchanged("jiny")),
            Ok(Outcome::Conflict)
        );
        assert_eq!(
            calendar.put(&href, ITEM, Condition::Unchanged("v1")),
            Ok(Outcome::Done(Some("v2".to_owned())))
        );

        let changes = calendar.changes(None).unwrap();
        assert!(changes.full);
        assert_eq!(changes.token.as_deref(), Some("t1"));
        assert_eq!(
            changes.changed,
            vec![Listed {
                href: href.clone(),
                etag: "v2".to_owned()
            }]
        );
        let fetched = calendar.fetch(std::slice::from_ref(&href)).unwrap();
        assert_eq!(fetched.len(), 1);
        assert_eq!(fetched[0].etag, "v2");
        // Konce řádků v XML se čtou jako `LF`; čtení položky si poradí s obojím.
        assert_eq!(fetched[0].data, ITEM.replace("\r\n", "\n"));

        assert_eq!(calendar.delete(&href, "v1"), Ok(Outcome::Conflict));
        assert_eq!(calendar.delete(&href, "v2"), Ok(Outcome::Done(None)));
        assert_eq!(calendar.delete(&href, "v2"), Ok(Outcome::Done(None)));
        assert!(items.lock().unwrap().is_empty());
    }

    #[test]
    fn an_incremental_listing_reports_deleted_items() {
        let (origin, _) = server(true);
        let changes = client(&origin).changes(Some("t1")).unwrap();
        assert!(!changes.full);
        assert!(changes.changed.is_empty());
        assert_eq!(changes.removed, vec![format!("{TASKS}smazane.ics")]);
    }

    #[test]
    fn an_expired_token_starts_a_full_listing() {
        let (origin, _) = server(true);
        let changes = client(&origin).changes(Some("stary")).unwrap();
        assert!(changes.full);
        assert_eq!(changes.token.as_deref(), Some("t1"));
    }

    #[test]
    fn a_server_without_sync_collection_is_listed_by_etags() {
        let (origin, _) = server(false);
        let calendar = client(&origin);
        let href = calendar.href_for("a1");
        calendar.put(&href, ITEM, Condition::New).unwrap();
        let changes = calendar.changes(None).unwrap();
        assert!(changes.full);
        assert_eq!(changes.token, None);
        assert_eq!(changes.changed.len(), 1);
    }

    #[test]
    fn items_outside_the_collection_are_never_touched() {
        let (origin, _) = server(true);
        let calendar = client(&origin);
        for href in [
            "/dav/calendars/user/osobni/a.ics",
            "/dav/calendars/user/ukoly/../osobni/a.ics",
            TASKS,
            "/jinde.ics",
        ] {
            assert!(calendar.put(href, ITEM, Condition::New).is_err(), "{href}");
            assert!(calendar.delete(href, "v1").is_err(), "{href}");
            assert_eq!(calendar.fetch(&[href.to_owned()]), Ok(Vec::new()), "{href}");
        }
    }

    #[test]
    fn hrefs_to_another_server_are_ignored() {
        let body = multistatus(
            "<d:response><d:href>https://jinde.example/dav/a.ics</d:href></d:response>\
             <d:response><d:href>https://tady.example/dav/b.ics</d:href></d:response>\
             <d:response><d:href>/dav/c.ics</d:href></d:response>",
        );
        let (entries, token) = parse_multistatus(&body, "https://tady.example").unwrap();
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["/dav/b.ics", "/dav/c.ics"]);
        assert_eq!(token, None);
    }

    #[test]
    fn bad_addresses_and_missing_logins_are_refused() {
        assert!(CalDav::new("http://server.example/dav/", "user", "heslo", false).is_err());
        assert!(CalDav::new("https://user@server.example/dav/", "user", "heslo", false).is_err());
        assert!(CalDav::new("https://server.example/dav/", "", "heslo", false).is_err());
        assert!(CalDav::new("https://server.example/dav/", "user", "", false).is_err());
        let ok = CalDav::new("https://server.example/dav/ukoly", "user", "heslo", false).unwrap();
        assert_eq!(ok.id(), "https://server.example/dav/ukoly/");
    }

    /// Zkouška proti skutečnému serveru CalDAV. Adresa serveru nebo účtu, uživatel a heslo se
    /// berou z proměnných `SAMAR_CALDAV_URL`, `SAMAR_CALDAV_USER` a `SAMAR_CALDAV_PASSWORD`;
    /// položku, kterou založí, po sobě smaže.
    #[test]
    #[ignore = "potřebuje skutečný server CalDAV v proměnných SAMAR_CALDAV_*"]
    fn talks_to_a_real_server() {
        let var = |name: &str| std::env::var(name).unwrap();
        let (url, user, password) = (
            var("SAMAR_CALDAV_URL"),
            var("SAMAR_CALDAV_USER"),
            var("SAMAR_CALDAV_PASSWORD"),
        );
        let http = url.starts_with("http://");
        let found = CalDav::discover(&url, &user, &password, http).unwrap();
        assert!(!found.is_empty());
        let calendar = CalDav::new(&found[0].url, &user, &password, http).unwrap();
        assert_eq!(calendar.check(), Check::Ok);

        let first = calendar.changes(None).unwrap();
        assert!(first.full);
        let href = calendar.href_for("samar-zkouska-1");
        let Outcome::Done(etag) = calendar.put(&href, ITEM, Condition::New).unwrap() else {
            panic!("položka už na serveru je");
        };
        assert_eq!(
            calendar.put(&href, ITEM, Condition::New),
            Ok(Outcome::Conflict)
        );

        let listed = calendar.changes(first.token.as_deref()).unwrap();
        let entry = listed.changed.iter().find(|l| l.href == href).unwrap();
        let fetched = calendar.fetch(std::slice::from_ref(&href)).unwrap();
        assert_eq!(fetched.len(), 1);
        assert_eq!(fetched[0].etag, entry.etag);
        assert!(fetched[0].data.contains("SUMMARY:A & <B>"));
        if let Some(etag) = etag {
            assert_eq!(etag, entry.etag);
        }

        assert_eq!(calendar.delete(&href, "spatny-etag"), Ok(Outcome::Conflict));
        assert_eq!(calendar.delete(&href, &entry.etag), Ok(Outcome::Done(None)));
        if let Some(token) = listed.token {
            let after = calendar.changes(Some(&token)).unwrap();
            assert!(after.removed.contains(&href) || after.full);
        }
    }
}
