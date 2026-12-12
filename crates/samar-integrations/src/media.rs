//! Import filmů, seriálů, hudby a her z veřejných API jako poznámek (Media DB).
//!
//! Zdroje bez klíče: TVmaze (seriály), Wikidata (filmy), iTunes Search (hudba) a obchod Steam
//! (hry). iTunes pro filmy nevrací nic (#146).
//! Výsledek se zapíše jako poznámka s frontmatterem (typ, název, rok, žánry, odkaz, obálka).

use serde_json::Value;

use crate::http;

/// Druh média.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Series,
    Movie,
    Music,
    Game,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Series, Kind::Movie, Kind::Music, Kind::Game];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Series => "Seriál",
            Kind::Movie => "Film",
            Kind::Music => "Album",
            Kind::Game => "Hra",
        }
    }

    /// Hodnota `type` ve frontmatteru a název složky.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Series => "seriál",
            Kind::Movie => "film",
            Kind::Music => "album",
            Kind::Game => "hra",
        }
    }

    pub fn folder(self) -> &'static str {
        match self {
            Kind::Series => "Seriály",
            Kind::Movie => "Filmy",
            Kind::Music => "Hudba",
            Kind::Game => "Hry",
        }
    }
}

/// Nalezená položka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub year: Option<u32>,
    /// Autor, interpret nebo televize.
    pub creator: Option<String>,
    pub summary: String,
    pub genres: Vec<String>,
    pub url: String,
    pub cover: Option<String>,
}

/// Nejvíc výsledků hledání.
pub const MAX_RESULTS: usize = 12;

/// Adresa hledání.
pub fn search_url(kind: Kind, query: &str) -> String {
    let q = http::encode(query.trim());
    match kind {
        Kind::Series => format!("https://api.tvmaze.com/search/shows?q={q}"),
        Kind::Movie => format!(
            "https://query.wikidata.org/sparql?format=json&query={}",
            http::encode(&movie_query(query))
        ),
        Kind::Music => format!(
            "https://itunes.apple.com/search?media=music&entity=album&limit={MAX_RESULTS}&term={q}"
        ),
        Kind::Game => {
            format!("https://store.steampowered.com/api/storesearch/?term={q}&l=czech&cc=CZ")
        }
    }
}

/// Dotaz SPARQL na filmy (instance Q11424) ve Wikidatech: fulltext Wikidat, rok premiéry, režisér,
/// žánr a obrázek; názvy česky, jinak anglicky.
fn movie_query(query: &str) -> String {
    // Hledaný text jde do řetězce SPARQL: bez uvozovek, zpětných lomítek a konců řádků.
    let term: String = query
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '"' | '\\') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    format!(
        r#"SELECT ?item ?itemLabel ?itemDescription (MIN(?date) AS ?released)
  (SAMPLE(?directorLabel) AS ?director) (GROUP_CONCAT(DISTINCT ?genreLabel; separator="|") AS ?genres)
  (SAMPLE(?image) AS ?poster) (MIN(?ordinal) AS ?rank) WHERE {{
  SERVICE wikibase:mwapi {{
    bd:serviceParam wikibase:api "Search"; wikibase:endpoint "www.wikidata.org";
      mwapi:srsearch "{term} haswbstatement:P31=Q11424"; mwapi:srlimit "{MAX_RESULTS}".
    ?item wikibase:apiOutputItem mwapi:title. ?ordinal wikibase:apiOrdinal true.
  }}
  OPTIONAL {{ ?item wdt:P577 ?date }}
  OPTIONAL {{ ?item wdt:P57 ?d. ?d rdfs:label ?directorLabel FILTER(LANG(?directorLabel) = "en") }}
  OPTIONAL {{ ?item wdt:P136 ?g. ?g rdfs:label ?genreLabel FILTER(LANG(?genreLabel) = "cs") }}
  OPTIONAL {{ ?item wdt:P18 ?image }}
  SERVICE wikibase:label {{ bd:serviceParam wikibase:language "cs,en". }}
}} GROUP BY ?item ?itemLabel ?itemDescription ORDER BY ?rank"#
    )
}

/// Hodnota proměnné z výsledku SPARQL.
fn binding(entry: &Value, key: &str) -> Option<String> {
    entry.get(key).and_then(|v| text(v, "value"))
}

/// HTML úryvek → prostý text.
fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn year(date: &str) -> Option<u32> {
    date.get(..4)?
        .parse()
        .ok()
        .filter(|y| (1000..=2999).contains(y))
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Přečte odpověď hledání.
pub fn parse_results(kind: Kind, body: &str) -> Result<Vec<Item>, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| "Odpověď služby není JSON.".to_owned())?;
    let mut items = Vec::new();
    match kind {
        Kind::Series => {
            for entry in value
                .as_array()
                .ok_or("Odpověď služby nemá očekávaný tvar.")?
            {
                let Some(show) = entry.get("show") else {
                    continue;
                };
                let Some(title) = text(show, "name") else {
                    continue;
                };
                items.push(Item {
                    kind,
                    title,
                    year: text(show, "premiered").as_deref().and_then(year),
                    creator: ["network", "webChannel"]
                        .iter()
                        .find_map(|key| show.get(*key).and_then(|n| text(n, "name"))),
                    summary: text(show, "summary").map(|s| plain(&s)).unwrap_or_default(),
                    genres: show
                        .get("genres")
                        .and_then(Value::as_array)
                        .map(|g| {
                            g.iter()
                                .filter_map(|v| v.as_str().map(str::to_owned))
                                .collect()
                        })
                        .unwrap_or_default(),
                    url: text(show, "url").unwrap_or_default(),
                    cover: show.get("image").and_then(|i| text(i, "medium")),
                });
            }
        }
        Kind::Movie => {
            for entry in value
                .get("results")
                .and_then(|r| r.get("bindings"))
                .and_then(Value::as_array)
                .ok_or("Odpověď služby nemá očekávaný tvar.")?
            {
                let (Some(title), Some(url)) =
                    (binding(entry, "itemLabel"), binding(entry, "item"))
                else {
                    continue;
                };
                // Položka bez českého ani anglického názvu má jako název jen své Q-ID.
                if title.starts_with('Q') && title[1..].chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                items.push(Item {
                    kind,
                    title,
                    year: binding(entry, "released").as_deref().and_then(year),
                    creator: binding(entry, "director"),
                    summary: binding(entry, "itemDescription").unwrap_or_default(),
                    genres: binding(entry, "genres")
                        .map(|g| g.split('|').map(str::to_owned).collect())
                        .unwrap_or_default(),
                    url: url.replacen("http://", "https://", 1),
                    cover: binding(entry, "poster").map(|p| p.replacen("http://", "https://", 1)),
                });
            }
        }
        Kind::Music => {
            for entry in value
                .get("results")
                .and_then(Value::as_array)
                .ok_or("Odpověď služby nemá očekávaný tvar.")?
            {
                let Some(title) = text(entry, "collectionName") else {
                    continue;
                };
                items.push(Item {
                    kind,
                    title,
                    year: text(entry, "releaseDate").as_deref().and_then(year),
                    creator: text(entry, "artistName"),
                    summary: text(entry, "longDescription")
                        .or_else(|| text(entry, "shortDescription"))
                        .unwrap_or_default(),
                    genres: text(entry, "primaryGenreName").into_iter().collect(),
                    url: text(entry, "collectionViewUrl").unwrap_or_default(),
                    cover: text(entry, "artworkUrl100"),
                });
            }
        }
        Kind::Game => {
            for entry in value
                .get("items")
                .and_then(Value::as_array)
                .ok_or("Odpověď služby nemá očekávaný tvar.")?
            {
                let (Some(title), Some(id)) =
                    (text(entry, "name"), entry.get("id").and_then(Value::as_u64))
                else {
                    continue;
                };
                items.push(Item {
                    kind,
                    title,
                    year: None,
                    creator: None,
                    summary: String::new(),
                    genres: Vec::new(),
                    url: format!("https://store.steampowered.com/app/{id}"),
                    cover: text(entry, "tiny_image"),
                });
            }
        }
    }
    items.truncate(MAX_RESULTS);
    Ok(items)
}

/// Časový limit hledání. Dotazy na Wikidata (filmy) běžně trvají 2–8 s, občas přes 20 s,
/// a se společným limitem 15 s pak hledání filmů končilo chybou „timeout“.
fn timeout(kind: Kind) -> std::time::Duration {
    match kind {
        Kind::Movie => std::time::Duration::from_secs(45),
        _ => http::TIMEOUT,
    }
}

/// Vyhledá v API (jen `https`, bez klíče).
pub fn search(kind: Kind, query: &str) -> Result<Vec<Item>, String> {
    if query.trim().is_empty() {
        return Err("Zadej, co hledat.".to_owned());
    }
    parse_results(
        kind,
        &http::get_with_timeout(
            &search_url(kind, query),
            &[("Accept", "application/json".to_owned())],
            timeout(kind),
        )?,
    )
}

fn file_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    // Žádné `..` ani počáteční tečky: název nikdy neodkazuje do jiné složky ani není skrytý.
    let cleaned = cleaned.replace("..", " ");
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned.trim_start_matches('.').trim();
    let short: String = cleaned.chars().take(80).collect();
    if short.is_empty() {
        "Bez názvu".to_owned()
    } else {
        short
    }
}

/// Hodnota YAML: v uvozovkách, když je to potřeba. Řídicí znaky (konec řádku, tabulátor…) se
/// nikdy nepropustí: v hodnotě z cizího API by jinak mohly založit další klíče frontmatteru.
fn yaml(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let value = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let risky = value.is_empty()
        || value.starts_with(|c: char| "-?:,[]{}#&*!|>'\"%@`".contains(c))
        || value.contains(": ")
        || value.contains(" #")
        || matches!(
            value.as_str(),
            "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
        )
        || value.parse::<f64>().is_ok();
    if risky {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        value
    }
}

/// Poznámka k položce: relativní cesta (`Média/Seriály/Název.md`) a Markdown.
pub fn note_for(item: &Item) -> (String, String) {
    let name = file_name(&item.title);
    let path = format!("Média/{}/{name}.md", item.kind.folder());
    let mut text = String::from("---\n");
    text.push_str(&format!("type: {}\n", item.kind.id()));
    text.push_str(&format!("title: {}\n", yaml(&item.title)));
    if let Some(year) = item.year {
        text.push_str(&format!("year: {year}\n"));
    }
    if let Some(creator) = &item.creator {
        text.push_str(&format!("creator: {}\n", yaml(creator)));
    }
    if !item.genres.is_empty() {
        let genres: Vec<String> = item.genres.iter().map(|g| yaml(g)).collect();
        text.push_str(&format!("genres: [{}]\n", genres.join(", ")));
    }
    if !item.url.is_empty() {
        text.push_str(&format!("url: {}\n", yaml(&item.url)));
    }
    if let Some(cover) = &item.cover {
        text.push_str(&format!("cover: {}\n", yaml(cover)));
    }
    text.push_str("status: chci\n");
    text.push_str(&format!(
        "tags: [media/{}]\n---\n# {}\n",
        item.kind.id(),
        item.title.replace('\n', " ")
    ));
    if !item.summary.is_empty() {
        text.push_str(&format!("\n{}\n", item.summary));
    }
    (path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_search_urls() {
        assert_eq!(
            search_url(Kind::Series, " Dark "),
            "https://api.tvmaze.com/search/shows?q=Dark"
        );
        assert!(
            timeout(Kind::Movie) > http::TIMEOUT,
            "Wikidata odpovídají pomaleji"
        );
        assert_eq!(timeout(Kind::Series), http::TIMEOUT);
        let movie = search_url(Kind::Movie, "Pán \"prstenů\"");
        assert!(movie.starts_with("https://query.wikidata.org/sparql?format=json&query="));
        assert!(movie.contains("P%C3%A1n%20%20prsten%C5%AF%20%20haswbstatement"));
        assert!(search_url(Kind::Music, "a").contains("entity=album"));
        assert!(search_url(Kind::Game, "a&b").contains("term=a%26b"));
        assert!(
            Kind::ALL
                .iter()
                .all(|k| search_url(*k, "x").starts_with("https://"))
        );
    }

    #[test]
    fn parses_tvmaze() {
        let body = r#"[{"score":1,"show":{"name":"Dark","premiered":"2017-12-01","genres":["Drama","Sci-Fi"],
          "network":null,"webChannel":{"name":"Netflix"},"url":"https://www.tvmaze.com/shows/1",
          "summary":"<p>Čas &amp; <b>rodina</b>.</p>","image":{"medium":"https://x/y.jpg"}}},{"show":{}}]"#;
        let items = parse_results(Kind::Series, body).expect("platné");
        assert_eq!(items.len(), 1);
        let dark = &items[0];
        assert_eq!((dark.title.as_str(), dark.year), ("Dark", Some(2017)));
        assert_eq!(dark.creator.as_deref(), Some("Netflix"));
        assert_eq!(dark.summary, "Čas & rodina.");
        assert_eq!(dark.genres, ["Drama", "Sci-Fi"]);
        assert_eq!(dark.cover.as_deref(), Some("https://x/y.jpg"));
    }

    #[test]
    fn parses_wikidata_movies_and_itunes_albums() {
        let movies = r#"{"head":{},"results":{"bindings":[
          {"item":{"type":"uri","value":"http://www.wikidata.org/entity/Q83495"},
           "itemLabel":{"type":"literal","value":"Matrix"},
           "itemDescription":{"type":"literal","value":"film z roku 1999"},
           "released":{"type":"literal","value":"1999-03-31T00:00:00Z"},
           "director":{"type":"literal","value":"Lilly Wachowski"},
           "genres":{"type":"literal","value":"kyberpunk|akční film"},
           "poster":{"type":"uri","value":"http://commons.wikimedia.org/wiki/Special:FilePath/M.png"}},
          {"item":{"type":"uri","value":"http://www.wikidata.org/entity/Q1"},
           "itemLabel":{"type":"literal","value":"Q1"}}]}}"#;
        let found = parse_results(Kind::Movie, movies).expect("platné");
        assert_eq!(found.len(), 1);
        let item = &found[0];
        assert_eq!((item.title.as_str(), item.year), ("Matrix", Some(1999)));
        assert_eq!(item.genres, ["kyberpunk", "akční film"]);
        assert_eq!(item.creator.as_deref(), Some("Lilly Wachowski"));
        assert_eq!(item.url, "https://www.wikidata.org/entity/Q83495");
        assert!(
            item.cover
                .as_deref()
                .is_some_and(|c| c.starts_with("https://"))
        );
        let albums = r#"{"results":[{"collectionName":"Kind of Blue","artistName":"Miles Davis",
          "releaseDate":"1959-08-17T07:00:00Z","collectionViewUrl":"https://itunes/a"},{"x":1}]}"#;
        let album = parse_results(Kind::Music, albums).expect("platné");
        assert_eq!(album.len(), 1);
        assert_eq!(album[0].creator.as_deref(), Some("Miles Davis"));
        assert_eq!(album[0].url, "https://itunes/a");
    }

    #[test]
    fn parses_steam() {
        let body = r#"{"total":2,"items":[{"id":620,"name":"Portal 2","tiny_image":"https://s/p.jpg"},{"name":"bez id"}]}"#;
        let games = parse_results(Kind::Game, body).expect("platné");
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].url, "https://store.steampowered.com/app/620");
    }

    #[test]
    fn rejects_unexpected_responses() {
        assert!(parse_results(Kind::Series, "{}").is_err());
        assert!(parse_results(Kind::Movie, "[]").is_err());
        assert!(parse_results(Kind::Game, "nejson").is_err());
        assert!(search(Kind::Movie, "  ").is_err());
    }

    #[test]
    fn writes_a_note_with_front_matter() {
        let item = Item {
            kind: Kind::Series,
            title: "Dark: Návrat?".into(),
            year: Some(2017),
            creator: Some("Netflix".into()),
            summary: "Čas.".into(),
            genres: vec!["Drama".into(), "Sci-Fi: mix".into()],
            url: "https://www.tvmaze.com/shows/1".into(),
            cover: None,
        };
        let (path, text) = note_for(&item);
        assert_eq!(path, "Média/Seriály/Dark Návrat.md");
        assert!(text.starts_with(
            "---\ntype: seriál\ntitle: \"Dark: Návrat?\"\nyear: 2017\ncreator: Netflix\n"
        ));
        assert!(text.contains("genres: [Drama, \"Sci-Fi: mix\"]"));
        assert!(text.contains("tags: [media/seriál]\n---\n# Dark: Návrat?\n\nČas.\n"));
    }

    #[test]
    fn values_from_the_api_cannot_add_front_matter_keys() {
        let item = Item {
            kind: Kind::Movie,
            title: "Film\ntype: evil\n---\n".into(),
            year: None,
            creator: Some("A\r\nstatus: hotovo".into()),
            summary: String::new(),
            genres: vec!["x\ty".into()],
            url: "https://a/b\nc: d".into(),
            cover: None,
        };
        let (_, text) = note_for(&item);
        let front = text.split("---\n").nth(1).expect("frontmatter");
        assert!(
            front.lines().all(|l| l.starts_with("type: film")
                || l.starts_with("title:")
                || l.starts_with("creator:")
                || l.starts_with("genres:")
                || l.starts_with("url:")
                || l.starts_with("status: chci")
                || l.starts_with("tags:")),
            "{front}"
        );
        assert_eq!(
            front.lines().filter(|l| l.starts_with("status:")).count(),
            1
        );
        assert_eq!(yaml("true"), "\"true\"");
        assert_eq!(yaml("2024"), "\"2024\"");
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("../../etc/passwd"), "etc passwd");
        assert_eq!(file_name("..skryté"), "skryté");
        assert_eq!(file_name("a/b\\c:d"), "a b c d");
        assert_eq!(file_name("///"), "Bez názvu");
        assert_eq!(file_name(&"x".repeat(200)).chars().count(), 80);
        assert!(
            !note_for(&Item {
                kind: Kind::Game,
                title: "../x".into(),
                year: None,
                creator: None,
                summary: String::new(),
                genres: vec![],
                url: String::new(),
                cover: None
            })
            .0
            .contains("..")
        );
    }
}
