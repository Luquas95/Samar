//! Jira Cloud: blok ` ```jira ` ukazuje stav úkolů (jeden úkol podle klíče, nebo výsledek JQL).
//!
//! ```text
//! key: PROJ-12            # jeden úkol, nebo
//! jql: project = PROJ AND status != Done ORDER BY updated DESC
//! max: 20                 # volitelně, nejvýš 50
//! ```
//!
//! Přihlášení (adresa, e-mail, API token) čte `samar-app` jen z globálního nastavení.

use base64::Engine;
use serde_json::Value;

use crate::http;

/// Nejvíc úkolů z jednoho dotazu.
pub const MAX_ISSUES: usize = 50;
const DEFAULT_MAX: usize = 20;
const MAX_JQL: usize = 500;
const FIELDS: &str = "summary,status,assignee,priority,issuetype";

/// Co blok chce.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Query {
    Key(String),
    Jql { jql: String, max: usize },
}

/// Úkol z Jiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub key: String,
    pub summary: String,
    pub status: String,
    pub assignee: Option<String>,
    pub priority: Option<String>,
    pub kind: String,
}

/// Přihlášení k Jiře.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// Adresa instance, např. `https://firma.atlassian.net`.
    pub base_url: String,
    pub email: String,
    pub token: String,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("base_url", &self.base_url)
            .field("email", &self.email)
            .field("token", &"***")
            .finish()
    }
}

impl Config {
    /// Ověří údaje a upraví adresu (bez lomítka na konci).
    pub fn new(base_url: &str, email: &str, token: &str) -> Result<Self, String> {
        let url = base_url.trim().trim_end_matches('/');
        let host = url
            .strip_prefix("https://")
            .ok_or_else(|| "Adresa Jiry musí začínat https://.".to_owned())?;
        if host.is_empty() || host.contains('@') || host.contains(char::is_whitespace) {
            return Err("Adresa Jiry není platná (bez přihlašovacích údajů a mezer).".to_owned());
        }
        if email.trim().is_empty() || token.trim().is_empty() {
            return Err("Chybí e-mail nebo API token Jiry v globálním nastavení.".to_owned());
        }
        Ok(Self {
            base_url: url.to_owned(),
            email: email.trim().to_owned(),
            token: token.trim().to_owned(),
        })
    }

    /// Odkaz na úkol v prohlížeči.
    pub fn browse_url(&self, key: &str) -> String {
        format!("{}/browse/{key}", self.base_url)
    }
}

fn valid_key(key: &str) -> bool {
    let Some((project, number)) = key.rsplit_once('-') else {
        return false;
    };
    let mut chars = project.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && project
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

/// Přečte zdroj bloku.
pub fn parse_block(source: &str) -> Result<Query, String> {
    let (mut key, mut jql, mut max) = (None, None, DEFAULT_MAX);
    for line in source.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("Řádek „{line}“ nemá tvar název: hodnota."))?;
        let value = value.trim();
        match name.trim() {
            "key" => key = Some(value.to_owned()),
            "jql" => jql = Some(value.to_owned()),
            "max" => {
                max = value
                    .parse::<usize>()
                    .map_err(|_| format!("max: „{value}“ není číslo."))?
                    .clamp(1, MAX_ISSUES);
            }
            other => return Err(format!("Neznámý řádek „{other}“ (key, jql, max).")),
        }
    }
    match (key, jql) {
        (Some(key), None) => {
            if valid_key(&key) {
                Ok(Query::Key(key))
            } else {
                Err(format!("„{key}“ není klíč úkolu (např. PROJ-12)."))
            }
        }
        (None, Some(jql)) => {
            if jql.is_empty() || jql.chars().count() > MAX_JQL {
                Err(format!("JQL musí mít 1 až {MAX_JQL} znaků."))
            } else {
                Ok(Query::Jql { jql, max })
            }
        }
        (Some(_), Some(_)) => Err("Zadej buď key, nebo jql, ne obojí.".to_owned()),
        (None, None) => Err("Zadej key: PROJ-12, nebo jql: …".to_owned()),
    }
}

/// Adresa dotazu na REST API.
pub fn request_url(config: &Config, query: &Query) -> String {
    match query {
        Query::Key(key) => format!("{}/rest/api/3/issue/{key}?fields={FIELDS}", config.base_url),
        Query::Jql { jql, max } => format!(
            "{}/rest/api/3/search/jql?jql={}&fields={FIELDS}&maxResults={max}",
            config.base_url,
            http::encode(jql)
        ),
    }
}

/// Začátek hlášky s důvodem, který poslala Jira.
const REASON_PREFIX: &str = "Jira: ";

fn issue_of(value: &Value) -> Option<Issue> {
    let fields = value.get("fields")?;
    let name = |field: &str| {
        fields
            .get(field)
            .and_then(|f| f.get("displayName").or_else(|| f.get("name")))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    Some(Issue {
        key: value.get("key")?.as_str()?.to_owned(),
        summary: fields
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        status: name("status").unwrap_or_default(),
        assignee: name("assignee"),
        priority: name("priority"),
        kind: name("issuetype").unwrap_or_default(),
    })
}

/// Přečte odpověď Jiry (jeden úkol nebo `issues`).
pub fn parse_response(body: &str) -> Result<Vec<Issue>, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| "Odpověď Jiry není JSON.".to_owned())?;
    if let Some(errors) = value.get("errorMessages").and_then(Value::as_array)
        && let Some(first) = errors.first().and_then(Value::as_str)
    {
        return Err(format!("{REASON_PREFIX}{first}"));
    }
    if let Some(issues) = value.get("issues").and_then(Value::as_array) {
        return Ok(issues
            .iter()
            .filter_map(issue_of)
            .take(MAX_ISSUES)
            .collect());
    }
    issue_of(&value)
        .map(|issue| vec![issue])
        .ok_or_else(|| "Odpověď Jiry nemá očekávaný tvar.".to_owned())
}

/// Stáhne úkoly z Jiry.
pub fn fetch(config: &Config, query: &Query) -> Result<Vec<Issue>, String> {
    let auth = base64::engine::general_purpose::STANDARD
        .encode(format!("{}:{}", config.email, config.token));
    let (status, body) = http::get_with_status(
        &request_url(config, query),
        &[
            ("Authorization", format!("Basic {auth}")),
            ("Accept", "application/json".to_owned()),
        ],
    )?;
    read_reply(status, &body)
}

/// Vyhodnotí odpověď podle stavového kódu. U chyby má přednost důvod, který poslala Jira
/// (`errorMessages`: chyba v JQL nebo neexistující úkol), před obecnou hláškou ke kódu.
fn read_reply(status: u16, body: &str) -> Result<Vec<Issue>, String> {
    if http::is_success(status) {
        return parse_response(body);
    }
    // Jen u špatného dotazu (400) a nenalezeného úkolu (404): u přihlášení a omezení počtu
    // dotazů je srozumitelnější vlastní hláška s radou.
    match parse_response(body) {
        Err(reason) if matches!(status, 400 | 404) && reason.starts_with(REASON_PREFIX) => {
            Err(reason)
        }
        _ => Err(http::status_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::new("https://firma.atlassian.net/", "a@b.cz", "tajne").expect("platné")
    }

    #[test]
    fn a_failed_reply_shows_the_reason_from_jira() {
        assert_eq!(
            read_reply(
                400,
                r#"{"errorMessages":["Error in the JQL Query"],"errors":{}}"#
            ),
            Err("Jira: Error in the JQL Query".to_owned())
        );
        assert_eq!(
            read_reply(404, r#"{"errorMessages":["Issue does not exist"]}"#),
            Err("Jira: Issue does not exist".to_owned())
        );
        // Bez důvodu v těle zůstává obecná hláška ke kódu, i kdyby tělo vypadalo jako úkol.
        assert_eq!(read_reply(404, ""), Err(http::status_error(404)));
        assert_eq!(read_reply(500, "<html>"), Err(http::status_error(500)));
        assert_eq!(
            read_reply(404, r#"{"key":"A-1","fields":{}}"#),
            Err(http::status_error(404))
        );
        // Odmítnuté přihlášení má vlastní hlášku s radou, i když Jira důvod pošle.
        assert_eq!(
            read_reply(401, r#"{"errorMessages":["unauthorized"]}"#),
            Err(http::status_error(401))
        );
        assert!(read_reply(200, r#"{"key":"A-1","fields":{"summary":"x"}}"#).is_ok());
    }

    #[test]
    fn parses_blocks() {
        assert_eq!(
            parse_block("key: PROJ-12"),
            Ok(Query::Key("PROJ-12".into()))
        );
        assert_eq!(
            parse_block("jql: project = PROJ # komentář\nmax: 500"),
            Ok(Query::Jql {
                jql: "project = PROJ".into(),
                max: MAX_ISSUES
            })
        );
        assert_eq!(
            parse_block("jql: a\n"),
            Ok(Query::Jql {
                jql: "a".into(),
                max: DEFAULT_MAX
            })
        );
        for bad in [
            "",
            "key: proj-1",
            "key: PROJ",
            "key: A-1\njql: x",
            "jql:",
            "max: 3",
            "x: 1",
            "text",
            "key: A-1\nmax: x",
        ] {
            assert!(parse_block(bad).is_err(), "{bad:?}");
        }
        assert!(parse_block(&format!("jql: {}", "a".repeat(501))).is_err());
    }

    #[test]
    fn builds_request_urls() {
        let c = config();
        assert_eq!(
            request_url(&c, &Query::Key("A-1".into())),
            "https://firma.atlassian.net/rest/api/3/issue/A-1?fields=summary,status,assignee,priority,issuetype"
        );
        let url = request_url(
            &c,
            &Query::Jql {
                jql: "project = A & x".into(),
                max: 5,
            },
        );
        assert!(url.contains("jql=project%20%3D%20A%20%26%20x&fields="));
        assert!(url.ends_with("maxResults=5"));
        assert_eq!(
            c.browse_url("A-1"),
            "https://firma.atlassian.net/browse/A-1"
        );
    }

    #[test]
    fn validates_the_configuration() {
        assert!(Config::new("http://x.cz", "a", "b").is_err());
        assert!(Config::new("https://u:p@x.cz", "a", "b").is_err());
        assert!(Config::new("https://", "a", "b").is_err());
        assert!(Config::new("https://x.cz", "", "b").is_err());
        assert!(Config::new("https://x.cz", "a", " ").is_err());
        // Token se nikdy nevypíše.
        assert!(!format!("{:?}", config()).contains("tajne"));
    }

    #[test]
    fn parses_search_and_single_responses() {
        let search = r#"{"issues":[
            {"key":"A-1","fields":{"summary":"Oprav","status":{"name":"In Progress"},
             "assignee":{"displayName":"Jan"},"priority":{"name":"High"},"issuetype":{"name":"Bug"}}},
            {"key":"A-2","fields":{"summary":"Bez řešitele","status":{"name":"To Do"},"assignee":null}},
            {"neznámé":1}]}"#;
        let issues = parse_response(search).expect("platné");
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].assignee.as_deref(), Some("Jan"));
        assert_eq!(issues[0].priority.as_deref(), Some("High"));
        assert_eq!(issues[1].assignee, None);
        assert_eq!(issues[1].status, "To Do");
        let single = r#"{"key":"B-7","fields":{"summary":"Jeden","status":{"name":"Done"}}}"#;
        assert_eq!(parse_response(single).expect("platné")[0].key, "B-7");
    }

    #[test]
    fn reports_errors_from_jira() {
        let error = r#"{"errorMessages":["Issue does not exist"],"errors":{}}"#;
        assert_eq!(
            parse_response(error),
            Err("Jira: Issue does not exist".into())
        );
        assert!(parse_response("<html>").is_err());
        assert!(parse_response("{}").is_err());
    }
}
