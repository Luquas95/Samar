//! Společné HTTP: jen `https`, časový limit, omezená velikost odpovědi.

use std::io::Read;
use std::time::Duration;

/// Největší přijatá odpověď.
const MAX_BODY: u64 = 2 * 1024 * 1024;
/// Výchozí časový limit celého dotazu.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(15);

/// Identifikace aplikace v `User-Agent` (bez osobních údajů).
pub(crate) const USER_AGENT: &str = concat!("Samar/", env!("CARGO_PKG_VERSION"));

/// Stáhne text z `url` (musí být `https`) s časovým limitem celého dotazu; `headers` jsou
/// dvojice název–hodnota. Neúspěšný stavový kód je chyba.
pub(crate) fn get_with_timeout(
    url: &str,
    headers: &[(&str, String)],
    timeout: Duration,
) -> Result<String, String> {
    let (status, body) = request(url, headers, timeout)?;
    if is_success(status) {
        Ok(body)
    } else {
        Err(status_error(status))
    }
}

/// Jako [`get_with_timeout`] s výchozím limitem, jen vrací i stavový kód a tělo chybové odpovědi (služba v něm může říct důvod).
pub(crate) fn get_with_status(
    url: &str,
    headers: &[(&str, String)],
) -> Result<(u16, String), String> {
    request(url, headers, TIMEOUT)
}

/// Je stavový kód úspěch (2xx)?
pub(crate) fn is_success(status: u16) -> bool {
    (200..300).contains(&status)
}

/// Hláška pro neúspěšný stavový kód.
pub(crate) fn status_error(status: u16) -> String {
    match status {
        401 | 403 => "Server odmítl přihlášení (zkontroluj údaje v nastavení).".to_owned(),
        404 => "Server vrátil 404 (nenalezeno).".to_owned(),
        429 => "Server omezuje počet dotazů (429), zkus to později.".to_owned(),
        other => format!("Server vrátil chybu {other}."),
    }
}

fn request(
    url: &str,
    headers: &[(&str, String)],
    timeout: Duration,
) -> Result<(u16, String), String> {
    if !url.starts_with("https://") {
        return Err("Povolené jsou jen adresy https.".to_owned());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(USER_AGENT)
        .https_only(true)
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = agent.get(url);
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    let response = request.call().map_err(|e| {
        format!(
            "Spojení se nezdařilo: {}",
            sanitize(&e.to_string(), headers)
        )
    })?;
    let status = response.status().as_u16();
    let mut body = String::new();
    let read = response
        .into_body()
        .into_reader()
        .take(MAX_BODY + 1)
        .read_to_string(&mut body);
    if !is_success(status) {
        // Tělo chybové odpovědi je jen doplněk: když nejde přečíst nebo je moc velké, stačí kód.
        if read.is_err() || body.len() as u64 > MAX_BODY {
            body.clear();
        }
        return Ok((status, body));
    }
    read.map_err(|_| "Odpověď serveru nejde přečíst.".to_owned())?;
    if body.len() as u64 > MAX_BODY {
        return Err("Odpověď serveru je příliš velká.".to_owned());
    }
    Ok((status, body))
}

/// Odstraní z chybové zprávy hodnoty hlaviček (tajné údaje se nesmí dostat do hlášení).
fn sanitize(message: &str, headers: &[(&str, String)]) -> String {
    let mut out = message.to_owned();
    for (_, value) in headers {
        if value.len() > 3 {
            out = out.replace(value.as_str(), "***");
        }
    }
    out
}

/// Procentové kódování součásti URL (RFC 3986, nechráněné znaky zůstanou).
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_unsafe_characters() {
        assert_eq!(encode("a b&c=č"), "a%20b%26c%3D%C4%8D");
        assert_eq!(encode("safe-_.~09"), "safe-_.~09");
    }

    #[test]
    fn plain_http_is_refused_without_a_request() {
        assert!(get_with_status("http://example.com", &[]).is_err());
        assert!(get_with_status("ftp://example.com", &[]).is_err());
    }

    #[test]
    fn secrets_are_masked_in_errors() {
        let headers = [("Authorization", "Basic SECRETVALUE".to_owned())];
        assert_eq!(
            sanitize("chyba Basic SECRETVALUE konec", &headers),
            "chyba *** konec"
        );
    }
}
