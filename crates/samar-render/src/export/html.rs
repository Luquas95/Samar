//! Poznámka jako HTML: samostatný dokument (export do souboru) nebo fragment (schránka).
//!
//! Obrázky, diagramy a vzorce jsou vložené jako `data:` URI nebo SVG, takže soubor nepotřebuje
//! nic dalšího a vložený fragment funguje i v e-mailu.

use std::fmt::Write as _;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Tag, TagEnd};

use super::{
    Images, allowed_html, callout_at, callout_color, callout_default_title, embed_width, events,
    paper_theme, prepare, safe_link,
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

/// Celý HTML dokument s titulkem a stylem.
pub fn to_html_document(markdown: &str, title: &str, images: Images<'_>) -> String {
    let body = to_html_fragment(markdown, images);
    format!(
        "<!DOCTYPE html>\n<html lang=\"cs\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<article>\n{body}</article>\n\
         </body>\n</html>\n",
        escape(title)
    )
}

/// Tělo poznámky jako HTML (bez `<html>` a stylu), např. pro schránku.
pub fn to_html_fragment(markdown: &str, images: Images<'_>) -> String {
    let prepared = prepare(markdown);
    let source = events(&prepared);
    let mapped = Mapper::new(images).map(&source);
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, mapped.into_iter());
    out
}

/// Převod událostí na události s vloženým HTML tam, kde Samar kreslí víc než CommonMark.
struct Mapper<'i> {
    images: Images<'i>,
    /// Pro každou otevřenou citaci: je to callout?
    quotes: Vec<bool>,
    /// Pro každý otevřený odkaz: je to wikilink?
    links: Vec<bool>,
}

impl<'i> Mapper<'i> {
    fn new(images: Images<'i>) -> Self {
        Self {
            images,
            quotes: Vec::new(),
            links: Vec::new(),
        }
    }

    fn map<'a>(&mut self, events: &[Event<'a>]) -> Vec<Event<'a>> {
        let mut out = Vec::with_capacity(events.len());
        let mut i = 0;
        while i < events.len() {
            match &events[i] {
                Event::Start(Tag::BlockQuote(_)) => {
                    if let Some((kind, title, end)) = callout_at(events, i) {
                        out.push(Event::Html(CowStr::from(format!(
                            "<div class=\"callout\" data-callout=\"{}\" style=\"border-color: {}\">\
                             <div class=\"callout-title\">",
                            escape(&kind),
                            callout_color(&kind)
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
                    if lang.trim().eq_ignore_ascii_case("mermaid") =>
                {
                    let end = block_end(events, i);
                    let source: String = text_of(&events[i + 1..end]);
                    match mermaid::render_svg(&source, &paper_theme()) {
                        Ok(diagram) => {
                            out.push(Event::Html(CowStr::from(format!(
                                "<figure class=\"mermaid\">{}</figure>\n",
                                diagram.svg
                            ))));
                        }
                        Err(_) => out.extend(events[i..=end].iter().cloned()),
                    }
                    i = end + 1;
                    continue;
                }
                Event::Start(Tag::Image { dest_url, .. }) => {
                    let end = image_end(events, i);
                    let alt = text_of(&events[i + 1..end]);
                    out.push(Event::InlineHtml(CowStr::from(self.image(dest_url, &alt))));
                    i = end + 1;
                    continue;
                }
                Event::Start(Tag::Link {
                    link_type: LinkType::WikiLink { .. },
                    ..
                }) => {
                    self.links.push(true);
                    out.push(Event::InlineHtml(CowStr::Borrowed(
                        "<span class=\"internal-link\">",
                    )));
                }
                // Odkaz s nebezpečným schématem (`javascript:`…) zůstane jen textem.
                Event::Start(Tag::Link { dest_url, .. }) if !safe_link(dest_url) => {
                    self.links.push(true);
                    out.push(Event::InlineHtml(CowStr::Borrowed("<span class=\"link\">")));
                }
                Event::Start(Tag::Link { .. }) => {
                    self.links.push(false);
                    out.push(events[i].clone());
                }
                Event::Html(html) | Event::InlineHtml(html) if !allowed_html(html) => {
                    out.push(Event::Text(html.clone()));
                }
                Event::End(TagEnd::Link) => {
                    if self.links.pop() == Some(true) {
                        out.push(Event::InlineHtml(CowStr::Borrowed("</span>")));
                    } else {
                        out.push(Event::End(TagEnd::Link));
                    }
                }
                Event::InlineMath(latex) => {
                    out.push(Event::InlineHtml(CowStr::from(math_html(latex, false))))
                }
                Event::DisplayMath(latex) => {
                    out.push(Event::InlineHtml(CowStr::from(math_html(latex, true))))
                }
                other => out.push(other.clone()),
            }
            i += 1;
        }
        out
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
            // Vložená poznámka nebo chybějící soubor: aspoň název.
            None => format!("<span class=\"internal-link\">{}</span>", escape(target)),
        }
    }
}

/// Vzorec jako PNG; když se nedá vysázet, zůstane zdroj v `<code>`.
fn math_html(latex: &str, display: bool) -> String {
    let style = MathStyle {
        display,
        size: 15.0,
        color: [0, 0, 0],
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
