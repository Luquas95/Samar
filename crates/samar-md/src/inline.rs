//! Prvky, které CommonMark nezná: wikilinky, embedy, tagy a ID bloků. Hledají se přímo
//! ve zdrojovém textu mimo kód, HTML a matematiku.

use std::ops::Range;

use crate::{BlockId, Document, Link, LinkKind, Tag};

/// Odkaz z události `Link` / `Image`. Vrátí `None` u odkazů mimo vault (`https:`, `mailto:`…).
pub(crate) fn markdown_link(dest: &str, image: bool, range: Range<usize>) -> Option<Link> {
    if dest.is_empty() || is_external(dest) {
        return None;
    }
    let decoded = percent_decode(dest);
    let (target, fragment) = match decoded.split_once('#') {
        Some((target, fragment)) => (target, Some(fragment)),
        None => (decoded.as_str(), None),
    };
    let (heading, block) = split_fragment(fragment);
    Some(Link {
        kind: if image {
            LinkKind::Embed
        } else {
            LinkKind::Markdown
        },
        target: target.to_owned(),
        heading,
        block,
        alias: None,
        range,
    })
}

/// Míří odkaz mimo vault? Má schéma (`https:`, `mailto:`…); jednopísmenné schéma je disk
/// Windows (`C:`), to se nepočítá.
pub fn is_external(dest: &str) -> bool {
    dest.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                bytes.get(i + 1).and_then(|b| hex(*b)),
                bytes.get(i + 2).and_then(|b| hex(*b)),
            )
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

fn split_fragment(fragment: Option<&str>) -> (Option<String>, Option<String>) {
    match fragment {
        None | Some("") => (None, None),
        Some(f) => match f.strip_prefix('^') {
            Some(block) => (None, Some(block.to_owned())),
            None => (Some(f.to_owned()), None),
        },
    }
}

/// Úseky komentářů `%% … %%` (i víceřádkové) od `from`; `skip` je kód, HTML a matematika,
/// ve kterých `%%` komentář neotevírá. Nezavřený komentář sahá do konce textu, stejně jako
/// při zvýraznění v editoru.
pub(crate) fn comment_ranges(text: &str, from: usize, skip: &[Range<usize>]) -> Vec<Range<usize>> {
    let in_skip = |at: usize| skip.iter().any(|r| r.start <= at && at < r.end);
    let mut ranges = Vec::new();
    let mut open: Option<usize> = None;
    let mut i = from;
    while let Some(found) = text[i..].find("%%") {
        let at = i + found;
        i = at + 2;
        if in_skip(at) {
            continue;
        }
        match open.take() {
            Some(start) => ranges.push(start..i),
            None => open = Some(at),
        }
    }
    if let Some(start) = open {
        ranges.push(start..text.len());
    }
    ranges
}

/// Najde wikilinky, embedy, tagy a ID bloků v `text` od `from` (za frontmatterem).
/// `skip` jsou úseky, které se přeskočí (kód, HTML, matematika).
pub(crate) fn scan(text: &str, from: usize, skip: &mut [Range<usize>], doc: &mut Document) {
    skip.sort_by_key(|r| r.start);
    let mut skip = skip.iter().peekable();
    let mut i = from;
    while i < text.len() {
        while skip.next_if(|r| r.end <= i).is_some() {}
        if let Some(r) = skip.peek()
            && r.start <= i
        {
            i = r.end;
            continue;
        }
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or(' ');
        match c {
            '\\' => i += 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            '!' if rest.starts_with("![[") => match wikilink(text, i + 1, LinkKind::Embed) {
                Some(link) => {
                    let end = link.range.end;
                    doc.links.push(Link {
                        range: i..end,
                        ..link
                    });
                    i = end;
                }
                None => i += 1,
            },
            '[' if rest.starts_with("[[") => match wikilink(text, i, LinkKind::Wiki) {
                Some(link) => {
                    i = link.range.end;
                    doc.links.push(link);
                }
                None => i += 1,
            },
            '#' if is_tag_start(text, i) => {
                let name_len = tag_len(&rest[1..]);
                if name_len > 0 {
                    doc.tags.push(Tag {
                        name: rest[1..=name_len].to_owned(),
                        range: Some(i..i + 1 + name_len),
                    });
                }
                i += 1 + name_len;
            }
            '\n' => {
                block_id_before(text, from, i, doc);
                i += 1;
            }
            _ => i += c.len_utf8(),
        }
    }
    block_id_before(text, from, text.len(), doc);
}

/// Wikilink začínající na `start` (`[[`). Vrací odkaz s rozsahem `start..konec`.
fn wikilink(text: &str, start: usize, kind: LinkKind) -> Option<Link> {
    let inner_start = start + 2;
    let len = text[inner_start..].find([']', '[', '\n'])?;
    let inner_end = inner_start + len;
    if !text[inner_end..].starts_with("]]") {
        return None;
    }
    let inner = &text[inner_start..inner_end];
    let (reference, alias) = match inner.split_once('|') {
        // V tabulce je svislice aliasu escapovaná (`[[cíl\\|alias]]`).
        Some((reference, alias)) => (
            reference.strip_suffix('\\').unwrap_or(reference),
            Some(alias.trim().to_owned()),
        ),
        None => (inner, None),
    };
    let (target, fragment) = match reference.split_once('#') {
        Some((target, fragment)) => (target, Some(fragment.trim())),
        None => (reference, None),
    };
    let target = target.trim();
    if target.is_empty() && fragment.is_none() {
        return None;
    }
    let (heading, block) = split_fragment(fragment);
    Some(Link {
        kind,
        target: target.to_owned(),
        heading,
        block,
        alias: alias.filter(|a| !a.is_empty()),
        range: start..inner_end + 2,
    })
}

fn is_tag_start(text: &str, at: usize) -> bool {
    text[..at]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace)
}

/// Délka názvu tagu na začátku `s` v bajtech; 0, pokud to tag není (např. `#2026`).
fn tag_len(s: &str) -> usize {
    let end = s
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/')))
        .unwrap_or(s.len());
    let name = s[..end].trim_end_matches('/');
    if name
        .chars()
        .any(|c| c.is_alphabetic() || c == '_' || c == '-')
    {
        name.len()
    } else {
        0
    }
}

/// Je-li řádek končící na `end` zakončený ` ^id`, zaznamená ho.
fn block_id_before(text: &str, from: usize, end: usize, doc: &mut Document) {
    let line_start = text[..end].rfind('\n').map_or(0, |n| n + 1).max(from);
    let line = text[line_start..end].trim_end();
    let Some(caret) = line.rfind('^') else {
        return;
    };
    let id = &line[caret + 1..];
    let separated = caret == 0 || line[..caret].ends_with(char::is_whitespace);
    if separated && !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        doc.block_ids.push(BlockId {
            id: id.to_owned(),
            range: line_start + caret..line_start + line.len(),
        });
    }
}
