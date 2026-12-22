//! Poznámka jako HTML: samostatný dokument (export do souboru) nebo fragment (schránka).
//!
//! Obrázky, diagramy a vzorce jsou vložené jako `data:` URI nebo SVG, takže soubor nepotřebuje
//! nic dalšího a vložený fragment funguje i v e-mailu.

use std::fmt::Write as _;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Tag, TagEnd};

use super::sanitize::sanitize_html;
use super::{
    Images, callout_at, callout_color, callout_default_title, callout_folded_at, embed_width,
    events, paper_theme, prepare, safe_link,
};
use crate::math::{self, MathStyle};
use crate::mermaid;

/// Styl samostatného dokumentu: světlé čtení a tisk.
const STYLE: &str = r#"
body { margin: 0; background: #fff; color: #222; }
article { max-width: 46rem; margin: 2rem auto; padding: 0 1.2rem;
  font: 16px/1.6 "Libertinus Serif", Georgia, serif; }
h1, h2, h3, h4, h5, h6 { line-height: 1.25; margin: 1.4em 0 0.5em; }
code, pre { font-family: "DejaVu Sans Mono", monospace; font-size: 0.9em; }
code { background: #f2f2f2; padding: 0.1em 0.3em; border-radius: 3px; }
pre { background: #f5f5f5; padding: 0.8em 1em; border-radius: 4px; overflow-x: auto; }
pre code { background: none; padding: 0; }
blockquote { margin: 1em 0; padding: 0 1em; border-left: 3px solid #bbb; color: #444; }
table { border-collapse: collapse; margin: 1em 0; }
th, td { border: 1px solid #bbb; padding: 0.3em 0.6em; }
th { background: #f2f2f2; }
img { max-width: 100%; }
mark { background: #fff2a8; }
hr { border: none; border-top: 1px solid #bbb; margin: 2em 0; }
.callout { margin: 1em 0; padding: 0.6em 1em; border-left: 4px solid; background: #f7f7f7; }
.callout-title { font-weight: bold; margin-bottom: 0.3em; }
.internal-link { color: #1a5fb4; }
.math-display { display: block; text-align: center; margin: 0.8em 0; }
.mermaid { text-align: center; margin: 1em 0; }
li:has(> input[type="checkbox"]) { list-style: none; margin-left: -1.3em; }
.footnote-definition { font-size: 0.9em; margin-top: 0.6em; }
.footnote-definition p { display: inline; margin-left: 0.3em; }
@media print { article { margin: 0; max-width: none; } }
"#;

/// Barvy stránky pro export v barvách tématu aplikace (místo papírového vzhledu). Barvy jsou
/// `[r, g, b]`; diagramy a vzorce se vykreslí v týchž barvách.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Pozadí stránky.
    pub background: [u8; 3],
    /// Běžný text.
    pub text: [u8; 3],
    /// Nadpisy.
    pub heading: [u8; 3],
    /// Tlumený text (citace).
    pub muted: [u8; 3],
    /// Odkazy.
    pub accent: [u8; 3],
    /// Čáry a rámečky tabulek.
    pub border: [u8; 3],
    /// Podklad kódu, záhlaví tabulek a calloutů.
    pub surface: [u8; 3],
    /// Barvy diagramů mermaid.
    pub diagram: mermaid::Theme,
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

impl Page {
    /// Styl, který přepíše barvy papírového stylu barvami tématu.
    fn style(&self) -> String {
        let (bg, fg, heading, muted, accent, border, surface) = (
            hex(self.background),
            hex(self.text),
            hex(self.heading),
            hex(self.muted),
            hex(self.accent),
            hex(self.border),
            hex(self.surface),
        );
        format!(
            "\nbody {{ background: {bg}; color: {fg}; }}\n\
             h1, h2, h3, h4, h5, h6 {{ color: {heading}; }}\n\
             a, .internal-link {{ color: {accent}; }}\n\
             code, pre, th, .callout {{ background: {surface}; }}\n\
             pre code {{ background: none; }}\n\
             blockquote {{ border-left-color: {border}; color: {muted}; }}\n\
             th, td {{ border-color: {border}; }}\n\
             hr {{ border-top-color: {border}; }}\n\
             mark {{ color: #222; }}\n"
        )
    }
}

/// Celý HTML dokument s titulkem a stylem.
pub fn to_html_document(markdown: &str, title: &str, images: Images<'_>) -> String {
    to_html_page(markdown, title, images, None)
}

/// Celý HTML dokument s titulkem; `page` = v barvách tématu, `None` = papírový vzhled.
pub fn to_html_page(
    markdown: &str,
    title: &str,
    images: Images<'_>,
    page: Option<&Page>,
) -> String {
    let prepared = prepare(markdown);
    let source = events(&prepared);
    let mut mapper = Mapper::new(images, None);
    mapper.page = page;
    let mapped = mapper.map(&source);
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, mapped.into_iter());
    let themed = page.map(Page::style).unwrap_or_default();
    format!(
        "<!DOCTYPE html>\n<html lang=\"cs\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<style>{STYLE}{themed}</style>\n</head>\n<body>\n<article>\n{body}</article>\n\
         </body>\n</html>\n",
        escape(title)
    )
}

/// Tělo poznámky jako HTML (bez `<html>` a stylu), např. pro schránku.
pub fn to_html_fragment(markdown: &str, images: Images<'_>) -> String {
    let prepared = prepare(markdown);
    let source = events(&prepared);
    let mapped = Mapper::new(images, None).map(&source);
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, mapped.into_iter());
    out
}

/// Zvýraznění bloku kódu pro režim čtení: (jazyk malými písmeny, zdroj) → obsah `<code>` jako
/// HTML (text escapovaný, úseky v `<span class="tok-…">`), `None` = bez zvýraznění.
pub type CodeHighlight<'a> = &'a (dyn Fn(&str, &str) -> Option<String> + Sync);

/// Začátek značky čísla řádku poznámky (soukromá oblast Unicode, v textu poznámky není). Volající
/// ji vloží na začátek textu úkolu (za `[ ] `) a nadpisu: `\u{E010}12\u{E011}`. Režim čtení z ní
/// udělá `data-line="12"` u zaškrtávátka a nadpisu a ze zbytku textu ji odstraní.
pub const LINE_MARK_START: char = '\u{E010}';
/// Konec značky čísla řádku.
pub const LINE_MARK_END: char = '\u{E011}';

/// Volby režimu čtení (aplikace pro Android): odkazy, tagy a úkoly jsou klikací, barvy podle
/// tématu, bloky vypnutých modulů zůstanou zdrojem.
///
/// Odkazy mají vlastní schémata, která aplikace zachytí: `samar-wiki:<cíl>` (wikilink),
/// `samar-md:<cíl>` (Markdown odkaz do vaultu), `samar-tag:<tag>`; cíl je zakódovaný jako
/// v URL (`%C3%BA`). Webové odkazy zůstanou, jak jsou. Zaškrtávátko úkolu je
/// `<input type="checkbox" class="task" data-line="N">`, nadpis má `data-line="N"`.
pub struct Reading<'a> {
    pub images: Images<'a>,
    /// Tmavé téma: diagramy v barvách AMOLED, jinak na bílém papíře.
    pub dark: bool,
    /// Barvy diagramů podle tématu aplikace; `None` = podle [`Reading::dark`].
    pub diagram_theme: Option<mermaid::Theme>,
    /// Barva textu vzorců.
    pub text_color: [u8; 3],
    /// Vykreslit diagramy mermaid (modul `mermaid`); jinak zůstanou kódem.
    pub mermaid: bool,
    /// Vysázet vzorce (modul `math`); jinak zůstanou textem `$…$`.
    pub math: bool,
    pub code: Option<CodeHighlight<'a>>,
}

impl std::fmt::Debug for Reading<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reading")
            .field("dark", &self.dark)
            .field("text_color", &self.text_color)
            .field("mermaid", &self.mermaid)
            .field("math", &self.math)
            .field("code", &self.code.is_some())
            .finish_non_exhaustive()
    }
}

/// Tělo poznámky jako HTML pro režim čtení (bez stylu; styl a skript přidá aplikace).
pub fn to_reading_html(markdown: &str, reading: &Reading<'_>) -> String {
    let prepared = prepare(markdown);
    let source = events(&prepared);
    let mapped = Mapper::new(reading.images, Some(reading)).map(&source);
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, mapped.into_iter());
    out
}

/// Číslo řádku ze značky na začátku textu (`\u{E010}12\u{E011}…`).
fn line_mark(text: &str) -> Option<usize> {
    let rest = text.strip_prefix(LINE_MARK_START)?;
    let (number, _) = rest.split_once(LINE_MARK_END)?;
    number.parse().ok()
}

/// Vlastní stav úkolu na začátku textu položky (`[/] text`): znak a zbytek textu za mezerou.
/// `[ ]` a `[x]` sem nepatří (ty rozpozná už `pulldown-cmark`).
fn custom_task(text: &str) -> Option<(char, &str)> {
    let mut chars = text.strip_prefix('[')?.chars();
    let symbol = chars.next()?;
    let rest = chars.as_str().strip_prefix(']')?;
    if matches!(symbol, ' ' | 'x' | 'X' | ']' | '[') || symbol.is_control() {
        return None;
    }
    match rest.strip_prefix(' ') {
        Some(rest) => Some((symbol, rest)),
        None if rest.is_empty() => Some((symbol, rest)),
        None => None,
    }
}

/// Je událost na indexu `at` první uvnitř položky seznamu (i volné, s odstavcem)?
fn item_start(events: &[Event<'_>], at: usize) -> bool {
    let before = |back: usize| at.checked_sub(back).and_then(|index| events.get(index));
    match before(1) {
        Some(Event::Start(Tag::Item)) => true,
        Some(Event::Start(Tag::Paragraph)) => matches!(before(2), Some(Event::Start(Tag::Item))),
        _ => false,
    }
}

/// Třída stavu úkolu podle výchozí sady stavů (jako plugin Tasks a motivy Obsidianu).
fn task_status_class(symbol: char) -> &'static str {
    match symbol {
        '/' => "task-in-progress",
        '-' => "task-cancelled",
        '>' => "task-forwarded",
        '<' => "task-scheduled",
        '?' => "task-question",
        '!' => "task-important",
        '"' => "task-quote",
        _ => "task-custom",
    }
}

/// Zaškrtávátko vlastního stavu úkolu: třída `task` (klepnutí přepne stav jako u `[ ]`), třída
/// podle stavu a `data-task` se znakem. Zaškrtnuté je jen zrušené `[-]` (přeškrtne se).
fn custom_checkbox(symbol: char, line: Option<usize>) -> String {
    let class = task_status_class(symbol);
    let data = escape(&symbol.to_string());
    let checked = if symbol == '-' { " checked" } else { "" };
    match line {
        Some(line) => format!(
            "<input type=\"checkbox\" class=\"task {class}\" data-task=\"{data}\" \
             data-line=\"{line}\"{checked}>"
        ),
        None => format!(
            "<input type=\"checkbox\" class=\"task {class}\" data-task=\"{data}\" \
             disabled{checked}>"
        ),
    }
}

/// Text bez značek čísel řádků.
fn strip_line_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for c in text.chars() {
        match c {
            LINE_MARK_START => inside = true,
            LINE_MARK_END => inside = false,
            _ if inside => {}
            _ => out.push(c),
        }
    }
    out
}

/// Zakóduje text do části URL (vše kromě písmen, číslic a `-_.~` jako `%XX` z UTF-8).
pub(super) fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Znak, který smí být ve jménu tagu (`#projekt/samar-2`).
fn tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// Rozdělí text na úseky: `(false, text)` obyčejný, `(true, jméno)` tag `#jméno`. Tag začíná
/// na začátku nebo za mezerou či závorkou a nesmí být jen z číslic (`#1` není tag).
fn split_tags(text: &str) -> Vec<(bool, String)> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut previous: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let starts = c == '#' && previous.is_none_or(|p| p.is_whitespace() || p == '(');
        if starts {
            let rest = &text[at + 1..];
            let name: String = rest.chars().take_while(|c| tag_char(*c)).collect();
            let name = name.trim_end_matches('/').to_owned();
            if !name.is_empty() && name.chars().any(|c| !c.is_ascii_digit()) {
                if !plain.is_empty() {
                    parts.push((false, std::mem::take(&mut plain)));
                }
                let skip = name.chars().count();
                for _ in 0..skip {
                    chars.next();
                }
                previous = name.chars().last();
                parts.push((true, name));
                continue;
            }
        }
        plain.push(c);
        previous = Some(c);
    }
    if !plain.is_empty() {
        parts.push((false, plain));
    }
    parts
}

/// Převod událostí na události s vloženým HTML tam, kde Samar kreslí víc než CommonMark.
struct Mapper<'i> {
    images: Images<'i>,
    /// Režim čtení (klikací odkazy, tagy, úkoly), `None` = export.
    reading: Option<&'i Reading<'i>>,
    /// Export v barvách tématu (vzorce a diagramy v jeho barvách).
    page: Option<&'i Page>,
    /// Pro každou otevřenou citaci: je to callout?
    quotes: Vec<bool>,
    /// Pro každý otevřený odkaz: vlastní konec (`</span>`, `</a>`), `None` = běžný odkaz.
    links: Vec<Option<&'static str>>,
}

impl<'i> Mapper<'i> {
    fn new(images: Images<'i>, reading: Option<&'i Reading<'i>>) -> Self {
        Self {
            images,
            reading,
            page: None,
            quotes: Vec::new(),
            links: Vec::new(),
        }
    }

    /// Text v režimu čtení: bez značek řádků, tagy jako odkazy (mimo jiné odkazy).
    fn reading_text<'a>(&self, text: &str, out: &mut Vec<Event<'a>>) {
        let text = strip_line_marks(text);
        if !self.links.is_empty() {
            out.push(Event::Text(CowStr::from(text)));
            return;
        }
        for (tag, part) in split_tags(&text) {
            if tag {
                out.push(Event::InlineHtml(CowStr::from(format!(
                    "<a class=\"tag\" href=\"samar-tag:{}\">",
                    percent(&part)
                ))));
                out.push(Event::Text(CowStr::from(format!("#{part}"))));
                out.push(Event::InlineHtml(CowStr::Borrowed("</a>")));
            } else {
                out.push(Event::Text(CowStr::from(part)));
            }
        }
    }

    /// Blok kódu v režimu čtení: zvýrazněný (je-li čím), jinak escapovaný text.
    fn reading_code(&self, reading: &Reading<'_>, language: &str, source: &str) -> String {
        let language = language
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_lowercase();
        let body = reading
            .code
            .and_then(|highlight| highlight(&language, source))
            .unwrap_or_else(|| escape(source));
        if language.is_empty() {
            format!("<pre><code>{body}</code></pre>\n")
        } else {
            format!(
                "<pre><code class=\"language-{}\">{body}</code></pre>\n",
                escape(&language)
            )
        }
    }

    fn map<'a>(&mut self, events: &[Event<'a>]) -> Vec<Event<'a>> {
        let mut out = Vec::with_capacity(events.len());
        let mut i = 0;
        while i < events.len() {
            match &events[i] {
                Event::Start(Tag::BlockQuote(_)) => {
                    if let Some((kind, title, end)) = callout_at(events, i) {
                        let color = callout_color(&kind);
                        let style = if self.reading.is_some() {
                            format!("border-color: {color}; --callout-color: {color}")
                        } else {
                            format!("border-color: {color}")
                        };
                        // Ve čtení jde sbalený callout (`[!druh]-`) rozbalit klepnutím na titulek.
                        let folded = if self.reading.is_some() && callout_folded_at(events, i) {
                            " is-collapsible is-collapsed"
                        } else {
                            ""
                        };
                        out.push(Event::Html(CowStr::from(format!(
                            "<div class=\"callout{folded}\" data-callout=\"{}\" style=\"{style}\">\
                             <div class=\"callout-title\">",
                            escape(&kind),
                        ))));
                        let inline = &events[i + 3..end];
                        if title.trim().is_empty() && inline.is_empty() {
                            out.push(Event::Text(CowStr::from(callout_default_title(&kind))));
                        } else {
                            if !title.is_empty() {
                                out.push(Event::Text(CowStr::from(title.to_owned())));
                            }
                            out.extend(self.map(inline));
                        }
                        out.push(Event::Html(CowStr::Borrowed("</div>\n")));
                        self.quotes.push(true);
                        i = end + 1;
                        continue;
                    }
                    self.quotes.push(false);
                    out.push(events[i].clone());
                }
                Event::End(TagEnd::BlockQuote(kind)) => {
                    if self.quotes.pop() == Some(true) {
                        out.push(Event::Html(CowStr::Borrowed("</div>\n")));
                    } else {
                        out.push(Event::End(TagEnd::BlockQuote(*kind)));
                    }
                }
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(lang)))
                    if lang.trim().eq_ignore_ascii_case("mermaid")
                        && self.reading.is_none_or(|r| r.mermaid) =>
                {
                    let end = block_end(events, i);
                    let source: String = text_of(&events[i + 1..end]);
                    let theme = match self.reading {
                        Some(Reading {
                            diagram_theme: Some(theme),
                            ..
                        }) => theme.clone(),
                        Some(reading) if reading.dark => mermaid::Theme::amoled(),
                        _ => match self.page {
                            Some(page) => page.diagram.clone(),
                            None => paper_theme(),
                        },
                    };
                    match mermaid::render_svg(&source, &theme) {
                        Ok(diagram) => {
                            out.push(Event::Html(CowStr::from(format!(
                                "<figure class=\"mermaid\">{}</figure>\n",
                                diagram.svg
                            ))));
                        }
                        Err(_) => match self.reading {
                            Some(reading) => out.push(Event::Html(CowStr::from(
                                self.reading_code(reading, "mermaid", &source),
                            ))),
                            None => out.extend(events[i..=end].iter().cloned()),
                        },
                    }
                    i = end + 1;
                    continue;
                }
                Event::Start(Tag::CodeBlock(kind)) if self.reading.is_some() => {
                    let end = block_end(events, i);
                    let source: String = text_of(&events[i + 1..end]);
                    let language = match kind {
                        CodeBlockKind::Fenced(lang) => lang.to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    if let Some(reading) = self.reading {
                        out.push(Event::Html(CowStr::from(
                            self.reading_code(reading, &language, &source),
                        )));
                    }
                    i = end + 1;
                    continue;
                }
                Event::Start(Tag::Heading { level, .. }) if self.reading.is_some() => {
                    let line = match events.get(i + 1) {
                        Some(Event::Text(text)) => line_mark(text),
                        _ => None,
                    };
                    match line {
                        Some(line) => out.push(Event::Html(CowStr::from(format!(
                            "<{level} data-line=\"{line}\">"
                        )))),
                        None => out.push(events[i].clone()),
                    }
                }
                Event::TaskListMarker(done) if self.reading.is_some() => {
                    let line = match events.get(i + 1) {
                        Some(Event::Text(text)) => line_mark(text),
                        _ => None,
                    };
                    let checked = if *done { " checked" } else { "" };
                    let html = match line {
                        Some(line) => format!(
                            "<input type=\"checkbox\" class=\"task\" data-line=\"{line}\"{checked}>"
                        ),
                        None => {
                            format!("<input type=\"checkbox\" class=\"task\" disabled{checked}>")
                        }
                    };
                    out.push(Event::InlineHtml(CowStr::from(html)));
                }
                Event::Text(text) if self.reading.is_some() => {
                    let text = text.to_string();
                    // Vlastní stav úkolu (`[/]`, `[-]`, `[?]`…): `pulldown-cmark` zná jen
                    // `[ ]` a `[x]`, zbytek je text na začátku položky.
                    match custom_task(&text).filter(|_| item_start(events, i)) {
                        Some((symbol, rest)) => {
                            out.push(Event::InlineHtml(CowStr::from(custom_checkbox(
                                symbol,
                                line_mark(rest),
                            ))));
                            self.reading_text(rest, &mut out);
                        }
                        None => self.reading_text(&text, &mut out),
                    }
                }
                // Export bez režimu čtení: vlastní stav úkolu je neaktivní zaškrtávátko.
                Event::Text(text) if item_start(events, i) && custom_task(text).is_some() => {
                    if let Some((symbol, rest)) = custom_task(text) {
                        out.push(Event::InlineHtml(CowStr::from(custom_checkbox(
                            symbol, None,
                        ))));
                        out.push(Event::Text(CowStr::from(rest.to_owned())));
                    }
                }
                Event::Start(Tag::Image { dest_url, .. }) => {
                    let end = image_end(events, i);
                    let alt = text_of(&events[i + 1..end]);
                    out.push(Event::InlineHtml(CowStr::from(
                        self.image(super::image_target(dest_url), &alt),
                    )));
                    i = end + 1;
                    continue;
                }
                Event::Start(Tag::Link {
                    link_type: LinkType::WikiLink { .. },
                    dest_url,
                    ..
                }) => {
                    if self.reading.is_some() {
                        self.links.push(Some("</a>"));
                        out.push(Event::InlineHtml(CowStr::from(format!(
                            "<a class=\"internal-link\" href=\"samar-wiki:{}\">",
                            percent(dest_url)
                        ))));
                    } else {
                        self.links.push(Some("</span>"));
                        out.push(Event::InlineHtml(CowStr::Borrowed(
                            "<span class=\"internal-link\">",
                        )));
                    }
                }
                // Odkaz s nebezpečným schématem (`javascript:`…) zůstane jen textem.
                Event::Start(Tag::Link { dest_url, .. }) if !safe_link(dest_url) => {
                    self.links.push(Some("</span>"));
                    out.push(Event::InlineHtml(CowStr::Borrowed("<span class=\"link\">")));
                }
                // Odkaz do vaultu (bez schématu) v režimu čtení otevře aplikace.
                Event::Start(Tag::Link { dest_url, .. })
                    if self.reading.is_some()
                        && !dest_url.contains(':')
                        && !dest_url.starts_with('#') =>
                {
                    self.links.push(Some("</a>"));
                    out.push(Event::InlineHtml(CowStr::from(format!(
                        "<a class=\"internal-link\" href=\"samar-md:{}\">",
                        percent(dest_url)
                    ))));
                }
                Event::Start(Tag::Link { .. }) => {
                    self.links.push(None);
                    out.push(events[i].clone());
                }
                // Syrové HTML z poznámky: jen bezpečná podmnožina, zbytek zůstane textem.
                Event::Html(html) => out.push(Event::Html(CowStr::from(sanitize_html(html)))),
                Event::InlineHtml(html) => {
                    out.push(Event::InlineHtml(CowStr::from(sanitize_html(html))));
                }
                Event::End(TagEnd::Link) => match self.links.pop() {
                    Some(Some(close)) => out.push(Event::InlineHtml(CowStr::Borrowed(close))),
                    _ => out.push(Event::End(TagEnd::Link)),
                },
                Event::InlineMath(latex) | Event::DisplayMath(latex)
                    if self.reading.is_some_and(|r| !r.math) =>
                {
                    let fence = if matches!(events[i], Event::DisplayMath(_)) {
                        "$$"
                    } else {
                        "$"
                    };
                    out.push(Event::Text(CowStr::from(format!("{fence}{latex}{fence}"))));
                }
                Event::InlineMath(latex) => out.push(Event::InlineHtml(CowStr::from(math_html(
                    latex,
                    false,
                    self.math_color(),
                )))),
                Event::DisplayMath(latex) => out.push(Event::InlineHtml(CowStr::from(math_html(
                    latex,
                    true,
                    self.math_color(),
                )))),
                other => out.push(other.clone()),
            }
            i += 1;
        }
        out
    }

    /// Barva vzorců: v režimu čtení podle tématu, v exportu černá.
    fn math_color(&self) -> [u8; 3] {
        match (self.reading, self.page) {
            (Some(reading), _) => reading.text_color,
            (None, Some(page)) => page.text,
            (None, None) => [0, 0, 0],
        }
    }

    /// `<img>` s obrázkem z vaultu jako `data:` URI; adresa z internetu zůstane odkazem.
    fn image(&self, target: &str, alt: &str) -> String {
        let width = embed_width(alt)
            .map(|w| format!(" width=\"{w}\""))
            .unwrap_or_default();
        let alt_text = if embed_width(alt).is_some() { "" } else { alt };
        if target.starts_with("http://") || target.starts_with("https://") {
            return format!(
                "<img src=\"{}\" alt=\"{}\"{width}>",
                escape(target),
                escape(alt_text)
            );
        }
        match (self.images)(target) {
            Some(image) => format!(
                "<img src=\"data:{};base64,{}\" alt=\"{}\"{width}>",
                image.mime(),
                base64(&image.bytes),
                escape(alt_text)
            ),
            // Vložená poznámka nebo chybějící soubor: aspoň název (v režimu čtení odkaz).
            None if self.reading.is_some() => format!(
                "<a class=\"internal-link\" href=\"samar-wiki:{}\">{}</a>",
                percent(target),
                escape(target)
            ),
            None => format!("<span class=\"internal-link\">{}</span>", escape(target)),
        }
    }
}

/// Vzorec jako PNG; když se nedá vysázet, zůstane zdroj v `<code>`.
fn math_html(latex: &str, display: bool, color: [u8; 3]) -> String {
    let style = MathStyle {
        display,
        size: 15.0,
        color,
    };
    match math::render_math_png(latex, style, 2.0) {
        Ok((png, width, height)) => {
            let img = format!(
                "<img class=\"math\" src=\"data:image/png;base64,{}\" alt=\"{}\" \
                 style=\"width: {width:.1}pt; height: {height:.1}pt; vertical-align: middle\">",
                base64(&png),
                escape(latex)
            );
            if display {
                format!("<span class=\"math-display\">{img}</span>")
            } else {
                img
            }
        }
        Err(_) => format!("<code>{}</code>", escape(latex)),
    }
}

/// Index konce bloku kódu, který začíná na `start`.
fn block_end(events: &[Event<'_>], start: usize) -> usize {
    (start..events.len())
        .find(|i| matches!(events[*i], Event::End(TagEnd::CodeBlock)))
        .unwrap_or(events.len() - 1)
}

/// Index konce obrázku (popisek může obsahovat vnořené značky).
fn image_end(events: &[Event<'_>], start: usize) -> usize {
    let mut depth = 0usize;
    for (i, event) in events.iter().enumerate().skip(start) {
        match event {
            Event::Start(Tag::Image { .. }) => depth += 1,
            Event::End(TagEnd::Image) => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    events.len() - 1
}

/// Prostý text událostí (popisek obrázku, zdroj diagramu).
pub(super) fn text_of(events: &[Event<'_>]) -> String {
    let mut out = String::new();
    for event in events {
        match event {
            Event::Text(text) | Event::Code(text) => out.push_str(text),
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            _ => {}
        }
    }
    out
}

/// Escapování textu a hodnot atributů.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Base64 (RFC 4648) pro `data:` URI.
pub(super) fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (index, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            if index <= chunk.len() {
                let _ = out.write_char(char::from(TABLE[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}
