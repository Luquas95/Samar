//! Export poznámky do HTML a PDF (ADR 0046).
//!
//! Obě cesty začínají stejně: z textu poznámky se odstraní komentáře `%% %%`, hlavičky calloutů
//! se označí a `pulldown-cmark` z toho udělá proud událostí. HTML vzniká z událostí přes
//! `pulldown_cmark::html`, PDF přes zdroj typstu, který se vysází stejně jako vzorce (`math`).
//! Obrázky dodává volající (z vaultu), diagramy mermaid a vzorce se vykreslí tady. Vlastní bloky
//! a embedy poznámek nahradí volající předem Markdownem výsledku ([`expand_blocks`]).

mod blocks;
mod html;
mod pdf;
mod sanitize;

use std::fmt;

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd};

use crate::mermaid;

pub use blocks::{CUSTOM_BLOCKS, Expand, Special, expand_blocks, quoted, tables_as_text};
pub use html::{
    CodeHighlight, LINE_MARK_END, LINE_MARK_START, Page, Reading, to_html_document,
    to_html_fragment, to_html_page, to_reading_html,
};
pub use pdf::{to_pdf, to_typst};

/// Obrázek z vaultu pro export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub bytes: Vec<u8>,
    /// Přípona podle obsahu nebo jména (`png`, `jpg`, `gif`, `webp`, `svg`).
    pub extension: String,
}

impl Image {
    /// MIME typ pro `data:` URI.
    pub fn mime(&self) -> &'static str {
        match self.extension.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "svg" => "image/svg+xml",
            "bmp" => "image/bmp",
            _ => "image/png",
        }
    }
}

/// Najde obrázek podle cíle odkazu (`obr.png`, `Přílohy/obr.png`); `None`, když chybí.
pub type Images<'a> = &'a (dyn Fn(&str) -> Option<Image> + Sync);

/// Přípona obrázku, který export umí vložit (podle jména souboru).
pub fn image_extension(target: &str) -> Option<String> {
    let name = target.rsplit('/').next()?;
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp"
    )
    .then_some(ext)
}

/// Chyba exportu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportError(pub String);

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ExportError {}

/// Začátek označené hlavičky calloutu (soukromá oblast Unicode, v textu poznámky není).
const CALLOUT: char = '\u{E000}';
/// Konec druhu calloutu v označené hlavičce.
const CALLOUT_END: char = '\u{E001}';
/// Sbalený callout (`[!druh]-`): značka za druhem v označené hlavičce.
const CALLOUT_FOLDED: char = '\u{E002}';
/// Značka zvýraznění `==…==` v proudu událostí (HTML ji nechá jako `<mark>`).
const MARK_OPEN: &str = "<mark class=\"samar-mark\">";
const MARK_CLOSE: &str = "</mark>";

/// Smí se odkaz s touto adresou dostat do exportu jako odkaz? Jen kotva, relativní cesta
/// a bezpečná schémata; `javascript:`, `data:`, `file:` a vlastní obslužné programy zůstanou textem.
pub(crate) fn safe_link(url: &str) -> bool {
    let url = url.trim();
    if url.chars().any(char::is_control) {
        return false;
    }
    match url.split_once(':') {
        Some((scheme, _)) if !scheme.contains(['/', '?', '#']) => matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http" | "https" | "mailto" | "tel" | "ftp"
        ),
        _ => true,
    }
}

/// Text poznámky připravený k rozboru: bez komentářů `%% %%` a s označenými hlavičkami
/// calloutů (`> [!tip] Titulek` → `> \u{E000}tip\u{E001}Titulek` a prázdný řádek citace, aby
/// titulek byl samostatný odstavec). Bloky kódu zůstanou beze změny.
fn prepare(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<String> = None;
    let mut in_comment = false;
    let mut in_math = false;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let trimmed = body.trim_start_matches(['>', ' ', '\t']);
        if let Some(open) = &fence {
            if trimmed.starts_with(open.as_str()) {
                fence = None;
            }
            out.push_str(line);
            continue;
        }
        if !in_comment && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
            let marker: String = trimmed
                .chars()
                .take_while(|c| *c == '`' || *c == '~')
                .collect();
            fence = Some(marker);
            out.push_str(line);
            continue;
        }
        let (kept, still) = strip_comments(body, in_comment);
        let was_comment = in_comment;
        in_comment = still;
        // Řádek celý v komentáři zmizí; nechat prázdný by rozdělil odstavec.
        if (was_comment || still) && kept.trim().is_empty() {
            continue;
        }
        // Značka bloku `^id` na konci odstavce nebo položky se nezobrazuje (jako v Obsidianu);
        // uvnitř bloku vzorce `$$` to může být mocnina.
        let math_fence = trimmed.matches("$$").count() % 2 == 1;
        let without_id = if in_math || math_fence {
            kept.as_str()
        } else {
            strip_block_id(&kept)
        };
        if math_fence {
            in_math = !in_math;
        }
        if without_id.len() != kept.len() && without_id.trim().is_empty() {
            continue;
        }
        let kept = without_id.to_owned();
        match callout_header(&kept) {
            Some((prefix, kind, folded, title)) => {
                let fold = if folded {
                    CALLOUT_FOLDED.to_string()
                } else {
                    String::new()
                };
                out.push_str(&format!(
                    "{prefix}{CALLOUT}{kind}{fold}{CALLOUT_END}{title}\n"
                ));
                out.push_str(prefix.trim_end());
                out.push('\n');
            }
            None => {
                out.push_str(&kept);
                out.push('\n');
            }
        }
    }
    out
}

/// Řádek bez značky bloku `^id` na konci (` ^blok-1`); jiný text vrátí beze změny. Značka musí
/// stát na začátku řádku nebo za mezerou a mít jen písmena bez diakritiky, číslice a `-`.
fn strip_block_id(line: &str) -> &str {
    let trimmed = line.trim_end();
    let Some(at) = trimmed.rfind('^') else {
        return line;
    };
    let (before, id) = (&trimmed[..at], &trimmed[at + 1..]);
    let valid = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if valid && (before.is_empty() || before.ends_with([' ', '\t'])) {
        before.trim_end()
    } else {
        line
    }
}

/// Odstraní z řádku úseky `%% … %%`; vrací zbytek a jestli komentář pokračuje dál.
fn strip_comments(line: &str, mut in_comment: bool) -> (String, bool) {
    let mut kept = String::new();
    let mut rest = line;
    loop {
        match rest.find("%%") {
            Some(at) => {
                if !in_comment {
                    kept.push_str(&rest[..at]);
                }
                in_comment = !in_comment;
                rest = &rest[at + 2..];
            }
            None => {
                if !in_comment {
                    kept.push_str(rest);
                }
                return (kept, in_comment);
            }
        }
    }
}

/// Hlavička calloutu `> [!druh]± titulek`: předpona s `>`, druh malými písmeny, zda je
/// ve výchozím stavu sbalený (`-`) a titulek.
fn callout_header(line: &str) -> Option<(&str, String, bool, &str)> {
    let quote_end = line
        .char_indices()
        .take_while(|(_, c)| matches!(c, '>' | ' ' | '\t'))
        .last()
        .map(|(i, c)| i + c.len_utf8())?;
    let (prefix, rest) = line.split_at(quote_end);
    if !prefix.contains('>') {
        return None;
    }
    let rest = rest.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let kind = &rest[..close];
    if kind.is_empty()
        || !kind
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let after = &rest[close + 1..];
    let folded = after.starts_with('-');
    let title = after.trim_start_matches(['+', '-']).trim();
    Some((prefix, kind.to_lowercase(), folded, title))
}

/// Rozbor připraveného textu: bez frontmatteru a se zvýrazněním `==…==` jako `<mark>`.
fn events(prepared: &str) -> Vec<Event<'_>> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut out = Vec::new();
    let mut in_metadata = false;
    let mut marked = false;
    for event in merge_text(Parser::new_ext(prepared, options)) {
        match event {
            Event::Start(Tag::MetadataBlock(_)) => in_metadata = true,
            Event::End(TagEnd::MetadataBlock(_)) => in_metadata = false,
            _ if in_metadata => {}
            Event::Text(text) if text.contains("==") => {
                let mut parts = text.split("==").peekable();
                while let Some(part) = parts.next() {
                    if !part.is_empty() {
                        out.push(Event::Text(CowStr::from(part.to_owned())));
                    }
                    if parts.peek().is_some() {
                        out.push(Event::InlineHtml(CowStr::Borrowed(if marked {
                            MARK_CLOSE
                        } else {
                            MARK_OPEN
                        })));
                        marked = !marked;
                    }
                }
            }
            Event::End(end) => {
                // Neuzavřené zvýraznění končí s blokem.
                if marked && block_end(&end) {
                    out.push(Event::InlineHtml(CowStr::Borrowed(MARK_CLOSE)));
                    marked = false;
                }
                out.push(Event::End(end));
            }
            other => out.push(other),
        }
    }
    out
}

/// Sousední textové události spojí do jedné (`pulldown-cmark` dělí text u `[`, `]` a dalších
/// znaků), aby šly rozpoznat značky přes celý text (`[/] úkol`, `==zvýraznění==`).
fn merge_text<'a>(events: impl Iterator<Item = Event<'a>>) -> Vec<Event<'a>> {
    let mut out: Vec<Event<'a>> = Vec::new();
    for event in events {
        if let Event::Text(next) = &event
            && let Some(Event::Text(previous)) = out.last_mut()
        {
            *previous = CowStr::from(format!("{previous}{next}"));
            continue;
        }
        out.push(event);
    }
    out
}

fn block_end(end: &TagEnd) -> bool {
    matches!(
        end,
        TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::TableCell
            | TagEnd::Item
            | TagEnd::BlockQuote(_)
            | TagEnd::FootnoteDefinition
    )
}

/// Callout začínající citací na indexu `at`: druh, zbytek textu titulku za značkou a index
/// konce odstavce s titulkem. Zda je sbalený, řekne [`callout_folded_at`].
fn callout_at<'e>(events: &'e [Event<'_>], at: usize) -> Option<(String, &'e str, usize)> {
    if !matches!(events.get(at + 1), Some(Event::Start(Tag::Paragraph))) {
        return None;
    }
    let Some(Event::Text(text)) = events.get(at + 2) else {
        return None;
    };
    let rest = text.strip_prefix(CALLOUT)?;
    let (kind, title) = rest.split_once(CALLOUT_END)?;
    let kind = kind.trim_end_matches(CALLOUT_FOLDED);
    let end =
        (at + 2..events.len()).find(|i| matches!(events[*i], Event::End(TagEnd::Paragraph)))?;
    Some((kind.to_owned(), title, end))
}

/// Zda je callout začínající citací na indexu `at` ve výchozím stavu sbalený (`[!druh]-`).
fn callout_folded_at(events: &[Event<'_>], at: usize) -> bool {
    matches!(events.get(at + 2), Some(Event::Text(text))
        if text.strip_prefix(CALLOUT).and_then(|rest| rest.split_once(CALLOUT_END))
            .is_some_and(|(kind, _)| kind.ends_with(CALLOUT_FOLDED)))
}

/// Titulek calloutu bez vlastního textu: druh s velkým písmenem (`tip` → `Tip`).
fn callout_default_title(kind: &str) -> String {
    let mut chars = kind.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Cíl obrázku bez lomítka, kterým se v tabulce escapuje svislice před šířkou
/// (`![[obr.png\|48]]`: pulldown-cmark z toho udělá cíl `obr.png\`).
fn image_target(dest: &str) -> &str {
    dest.strip_suffix('\\').unwrap_or(dest)
}

/// Šířka obrázku z popisku wikilinku `![[obr.png|300]]` nebo `|300x200`.
fn embed_width(alt: &str) -> Option<u32> {
    let size = alt.trim();
    let width = size.split_once('x').map_or(size, |(w, _)| w);
    width.parse().ok().filter(|w| *w > 0)
}

/// Téma diagramů pro export: tmavé čáry na bílém papíře.
fn paper_theme() -> mermaid::Theme {
    mermaid::Theme {
        text: [33, 33, 33],
        muted: [100, 100, 100],
        line: [33, 33, 33],
        node_fill: [255, 255, 255],
        node_stroke: [33, 33, 33],
        accent: [0, 110, 0],
        cluster_stroke: [130, 130, 130],
        background: [255, 255, 255],
        ..mermaid::Theme::amoled()
    }
}

/// Barva proužku calloutu podle druhu (jako v editoru: tip zelená, varování oranžová…).
fn callout_color(kind: &str) -> &'static str {
    match kind {
        "tip" | "hint" | "important" | "success" | "check" | "done" => "#2e8b57",
        "warning" | "caution" | "attention" | "question" | "help" | "faq" => "#d9822b",
        "danger" | "error" | "failure" | "fail" | "missing" | "bug" => "#c0392b",
        "example" | "quote" | "cite" => "#7d5ba6",
        _ => "#2f6fb5",
    }
}

#[cfg(test)]
mod tests;
