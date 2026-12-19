//! Bezpečná podmnožina syrového HTML z poznámky pro export a režim čtení.
//!
//! Projdou jen značky formátování (`<mark>`, `<span>`, `<kbd>`, `<sub>`, `<sup>`, `<br>`,
//! `<details>`, `<summary>`, …) s několika neškodnými atributy; styl jen s barvou písma
//! a pozadí. Ostatní značky (`<script>`, `<iframe>`, `<object>`, `<img>`…) zůstanou viditelným
//! textem, atributy `on…` a jiné se zahodí, odkaz smí vést jen na `http(s):` a `mailto:`.
//! Komentáře `<!-- -->` zmizí (jako v Obsidianu).

use super::{MARK_CLOSE, MARK_OPEN, html::escape};

/// Značky, které smí projít (malými písmeny).
const ALLOWED: &[&str] = &[
    "a",
    "abbr",
    "b",
    "blockquote",
    "br",
    "center",
    "code",
    "dd",
    "del",
    "details",
    "div",
    "dl",
    "dt",
    "em",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "q",
    "s",
    "small",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "th",
    "thead",
    "tr",
    "u",
    "ul",
    "wbr",
];

/// Prázdné značky (bez obsahu a bez koncové značky).
const VOID: &[&str] = &["br", "hr", "wbr"];

/// Syrové HTML z poznámky jako bezpečné HTML (viz popis modulu). Vlastní značky zvýraznění
/// (`<mark class="samar-mark">`) projdou beze změny.
pub(crate) fn sanitize_html(html: &str) -> String {
    if html == MARK_OPEN || html == MARK_CLOSE {
        return html.to_owned();
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        push_text(&rest[..at], &mut out);
        let from = &rest[at..];
        if let Some(after) = from.strip_prefix("<!--") {
            match after.find("-->") {
                Some(end) => rest = &after[end + 3..],
                None => {
                    push_text(from, &mut out);
                    rest = "";
                }
            }
            continue;
        }
        match parse_tag(from) {
            Some((tag, length)) => {
                match tag.render() {
                    Some(safe) => out.push_str(&safe),
                    None => out.push_str(&escape(&from[..length])),
                }
                rest = &from[length..];
            }
            None => {
                out.push_str("&lt;");
                rest = &from[1..];
            }
        }
    }
    push_text(rest, &mut out);
    out
}

/// Text mezi značkami: `<` a `>` escapované, `&` jen tam, kde nezačíná entitu (`&nbsp;`).
fn push_text(text: &str, out: &mut String) {
    for (at, c) in text.char_indices() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' if !starts_entity(&text[at + 1..]) => out.push_str("&amp;"),
            _ => out.push(c),
        }
    }
}

/// Začíná text (za `&`) entitou `nbsp;`, `#160;` nebo `#xA0;`?
fn starts_entity(text: &str) -> bool {
    let name: String = text
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '#')
        .collect();
    !name.is_empty() && name.len() <= 32 && text[name.len()..].starts_with(';')
}

/// Rozebraná značka.
#[derive(Debug)]
struct ParsedTag {
    name: String,
    closing: bool,
    attributes: Vec<(String, Option<String>)>,
}

impl ParsedTag {
    /// Bezpečná podoba značky, `None` = značka není povolená (zůstane textem).
    fn render(&self) -> Option<String> {
        let name = self.name.as_str();
        if !ALLOWED.contains(&name) {
            return None;
        }
        if self.closing {
            return Some(if VOID.contains(&name) {
                String::new()
            } else {
                format!("</{name}>")
            });
        }
        let mut out = format!("<{name}");
        for (attribute, value) in &self.attributes {
            if let Some(safe) = safe_attribute(name, attribute, value.as_deref()) {
                out.push(' ');
                out.push_str(&safe);
            }
        }
        out.push('>');
        Some(out)
    }
}

/// Rozebere značku na začátku `text` (`<…>`); vrací ji a její délku v bajtech.
fn parse_tag(text: &str) -> Option<(ParsedTag, usize)> {
    let mut at = 1;
    let closing = text[at..].starts_with('/');
    if closing {
        at += 1;
    }
    let name_len = text[at..]
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(text.len() - at);
    let name = &text[at..at + name_len];
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    at += name_len;
    let mut attributes = Vec::new();
    loop {
        let rest = &text[at..];
        let trimmed = rest.trim_start();
        at += rest.len() - trimmed.len();
        if trimmed.starts_with("/>") {
            at += 2;
            break;
        }
        if trimmed.starts_with('>') {
            at += 1;
            break;
        }
        if trimmed.is_empty() || closing {
            // Neuzavřená značka nebo atributy u koncové značky.
            return None;
        }
        let attr_len = trimmed
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/' | '"' | '\''))
            .unwrap_or(trimmed.len());
        if attr_len == 0 {
            return None;
        }
        let attribute = trimmed[..attr_len].to_ascii_lowercase();
        at += attr_len;
        let rest = &text[at..];
        let spaced = rest.trim_start();
        let value = if let Some(after_eq) = spaced.strip_prefix('=') {
            let value_text = after_eq.trim_start();
            at += rest.len() - value_text.len();
            let (value, length) = attribute_value(value_text)?;
            at += length;
            Some(value)
        } else {
            None
        };
        attributes.push((attribute, value));
    }
    Some((
        ParsedTag {
            name: name.to_ascii_lowercase(),
            closing,
            attributes,
        },
        at,
    ))
}

/// Hodnota atributu na začátku `text` (v uvozovkách nebo bez nich) a její délka.
fn attribute_value(text: &str) -> Option<(String, usize)> {
    let quote = text.chars().next()?;
    if quote == '"' || quote == '\'' {
        let end = text[1..].find(quote)?;
        return Some((text[1..1 + end].to_owned(), end + 2));
    }
    let length = text
        .find(|c: char| c.is_whitespace() || c == '>')
        .unwrap_or(text.len());
    (length > 0).then(|| (text[..length].to_owned(), length))
}

/// Hodnoty atributu `align`.
const ALIGN: &[&str] = &["left", "right", "center", "justify"];

/// Vlastnosti stylu, které smí projít (jen s barvou).
const COLOR_PROPERTIES: &[&str] = &["color", "background-color", "background"];

/// Bezpečný atribut `name="value"` značky `tag`, `None` = zahodit.
fn safe_attribute(tag: &str, attribute: &str, value: Option<&str>) -> Option<String> {
    let Some(value) = value else {
        return (attribute == "open" && tag == "details").then(|| "open".to_owned());
    };
    let value = value.trim();
    let safe = match attribute {
        "style" => return safe_style(value).map(|style| quoted(attribute, &style)),
        "title" => true,
        "align" => ALIGN.contains(&value.to_ascii_lowercase().as_str()),
        "colspan" | "rowspan" => matches!(tag, "td" | "th") && small_number(value),
        "color" => tag == "font" && safe_color(value),
        "href" => tag == "a" && safe_href(value),
        _ => false,
    };
    safe.then(|| quoted(attribute, value))
}

fn quoted(attribute: &str, value: &str) -> String {
    format!("{attribute}=\"{}\"", escape(value))
}

/// Kladné celé číslo nejvýš o třech číslicích (`colspan`).
fn small_number(value: &str) -> bool {
    (1..=3).contains(&value.len()) && value.chars().all(|c| c.is_ascii_digit())
}

/// Odkaz ze syrového HTML: jen absolutní `http(s):` a `mailto:` (cesty do vaultu mají vlastní
/// odkazy Markdownu).
fn safe_href(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    let scheme = ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme));
    scheme && super::safe_link(href)
}

/// Styl jen s barvou písma a pozadí; ostatní vlastnosti se zahodí. `None` = nic nezbylo.
fn safe_style(style: &str) -> Option<String> {
    let kept: Vec<String> = style
        .split(';')
        .filter_map(|declaration| {
            let (property, value) = declaration.split_once(':')?;
            let property = property.trim().to_ascii_lowercase();
            let value = value.trim();
            let allowed = COLOR_PROPERTIES.contains(&property.as_str()) && safe_color(value);
            allowed.then(|| format!("{property}: {value}"))
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// Barva CSS: `#rgb`, `#rrggbb(aa)`, jméno (`red`, `transparent`) nebo `rgb()`/`rgba()`/`hsl()`/
/// `hsla()` jen s čísly. Nic, co by šlo vyhodnotit jinak (`url(`, `var(`, `expression(`).
fn safe_color(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    if (1..=30).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphabetic()) {
        return true;
    }
    for function in ["rgb(", "rgba(", "hsl(", "hsla("] {
        let inner = value
            .strip_prefix(function)
            .and_then(|rest| rest.strip_suffix(')'));
        if let Some(inner) = inner {
            return inner.chars().all(color_number_char);
        }
    }
    false
}

/// Znak uvnitř `rgb(…)`: číslice, desetinná tečka, oddělovače a procenta.
fn color_number_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '.' | ',' | '%' | ' ' | '/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_tags_pass_with_colours_only() {
        assert_eq!(
            sanitize_html("<mark style=\"background: #ff0; position: fixed\">"),
            "<mark style=\"background: #ff0\">"
        );
        assert_eq!(
            sanitize_html("<span style='color:rgb(200, 0, 0)' class=x>"),
            "<span style=\"color: rgb(200, 0, 0)\">"
        );
        assert_eq!(sanitize_html("</span>"), "</span>");
        for tag in ["<br>", "<br/>", "<br />", "<BR>"] {
            assert_eq!(sanitize_html(tag), "<br>", "{tag}");
        }
        assert_eq!(sanitize_html("<kbd>"), "<kbd>");
        assert_eq!(sanitize_html("<sub>"), "<sub>");
        assert_eq!(sanitize_html("<sup>"), "<sup>");
        assert_eq!(
            sanitize_html("<details open>\n<summary>Více</summary>\n"),
            "<details open>\n<summary>Více</summary>\n"
        );
        assert_eq!(sanitize_html(MARK_OPEN), MARK_OPEN);
        assert_eq!(sanitize_html("a <!-- skryté --> b"), "a  b");
    }

    #[test]
    fn dangerous_markup_stays_text() {
        assert_eq!(
            sanitize_html("<script>alert(1)</script>"),
            "&lt;script&gt;alert(1)&lt;/script&gt;"
        );
        for bad in [
            "<iframe src=\"https://example.com\">",
            "<object data=\"x\">",
            "<img src=x onerror=alert(1)>",
            "<embed src=x>",
            "<style>",
        ] {
            let safe = sanitize_html(bad);
            assert!(safe.starts_with("&lt;"), "{bad} → {safe}");
            assert!(!safe.contains('<'), "{bad} → {safe}");
        }
        assert_eq!(
            sanitize_html("<span onclick=\"alert(1)\" onmouseover=x>"),
            "<span>"
        );
        assert_eq!(
            sanitize_html("<span style=\"color: red; background: url(javascript:x)\">"),
            "<span style=\"color: red\">"
        );
        assert_eq!(
            sanitize_html("<span style=\"color: expression(alert(1))\">"),
            "<span>"
        );
        assert_eq!(sanitize_html("<a href=\"javascript:alert(1)\">"), "<a>");
        assert_eq!(
            sanitize_html("<a href=\"java&#x73;cript:alert(1)\">"),
            "<a>"
        );
        assert_eq!(
            sanitize_html("<a href=\"https://example.com/?a=1&b=2\">"),
            "<a href=\"https://example.com/?a=1&amp;b=2\">"
        );
        assert_eq!(
            sanitize_html("1 < 2 & 3 &nbsp; >"),
            "1 &lt; 2 &amp; 3 &nbsp; &gt;"
        );
        assert_eq!(sanitize_html("<span"), "&lt;span");
        assert_eq!(sanitize_html("<!-- neuzavřený"), "&lt;!-- neuzavřený");
        assert_eq!(
            sanitize_html("</span onclick=x>"),
            "&lt;/span onclick=x&gt;"
        );
    }
}
