//! Pravidla uvnitř řádků: zvýraznění, kód v řádku, odkazy a holé adresy.

use std::collections::BTreeMap;
use std::ops::Range;

use super::edit::Edits;
use super::scan::Analysis;
use super::{LintRules, MarkStyle};

/// Náhrady bajtových úseků převedené na úpravy řádků (úsek nesmí přesahovat řádek).
fn to_edits(a: &Analysis, replacements: Vec<(Range<usize>, String)>) -> Edits {
    let mut by_line: BTreeMap<usize, Vec<(Range<usize>, String)>> = BTreeMap::new();
    for (range, text) in replacements {
        let line = a.line_of(range.start);
        let line_end = a.starts[line] + a.lines[line].len();
        if range.end > line_end || a.verbatim[line] || line < a.body_line {
            continue;
        }
        // Náhrada nesmí sahat do chráněného místa (kromě kódu, který mění MD038).
        let inside_code = a
            .code_spans
            .iter()
            .any(|c| c.start < range.start && range.end < c.end);
        if !inside_code && a.is_protected(&range) {
            continue;
        }
        by_line.entry(line).or_default().push((range, text));
    }
    let mut edits = Edits::default();
    for (line, mut list) in by_line {
        list.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        let start = a.starts[line];
        let mut fixed = a.lines[line].to_owned();
        let mut last = usize::MAX;
        for (range, text) in list {
            // Překrývající se náhrady: platí ta dřív v řádku.
            if range.end > last {
                continue;
            }
            fixed.replace_range(range.start - start..range.end - start, &text);
            last = range.start;
        }
        edits.set(line, fixed);
    }
    edits
}

/// MD038: mezery navíc na kraji kódu v řádku. Jedna mezera z obou stran zůstane (CommonMark ji
/// stejně ubere), kód začínající nebo končící `` ` `` ji potřebuje.
pub(super) fn md038(a: &Analysis, _: &LintRules) -> Edits {
    let mut replacements = Vec::new();
    for range in &a.code_spans {
        let slice = &a.text[range.clone()];
        let ticks = slice.chars().take_while(|c| *c == '`').count();
        if ticks == 0 || slice.len() < ticks * 2 || slice.contains('\n') {
            continue;
        }
        let inner = &slice[ticks..slice.len() - ticks];
        let trimmed = inner.trim_matches(' ');
        if trimmed.is_empty() || trimmed.len() == inner.len() {
            continue;
        }
        let leading = inner.len() - inner.trim_start_matches(' ').len();
        let trailing = inner.len() - inner.trim_end_matches(' ').len();
        if leading == 1 && trailing == 1 {
            continue;
        }
        let fixed = if trimmed.starts_with('`') || trimmed.ends_with('`') {
            format!(" {trimmed} ")
        } else {
            trimmed.to_owned()
        };
        if fixed != inner {
            replacements.push((range.start + ticks..range.end - ticks, fixed));
        }
    }
    to_edits(a, replacements)
}

/// Konec textu odkazu (`]`) v `slice` začínajícím `[`; přeskočí escapované znaky a kód.
fn link_text_end(slice: &str) -> Option<usize> {
    let bytes = slice.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'`' => return None,
            b'[' => depth += 1,
            b']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// MD039: mezery na kraji textu odkazu `[ text ](adresa)`.
pub(super) fn md039(a: &Analysis, _: &LintRules) -> Edits {
    let mut replacements = Vec::new();
    for range in &a.links {
        let slice = &a.text[range.clone()];
        if !slice.starts_with('[') || a.is_protected(range) {
            continue;
        }
        let Some(end) = link_text_end(slice) else {
            continue;
        };
        let inner = &slice[1..end];
        let trimmed = inner.trim();
        if trimmed.is_empty() || trimmed.len() == inner.len() || inner.contains('\n') {
            continue;
        }
        replacements.push((range.start + 1..range.start + end, trimmed.to_owned()));
    }
    to_edits(a, replacements)
}

/// Značka zvýraznění podle stylu, nebo podle prvního výskytu (`consistent`).
fn mark_char(style: MarkStyle, first: Option<char>) -> Option<char> {
    match style {
        MarkStyle::Asterisk => Some('*'),
        MarkStyle::Underscore => Some('_'),
        MarkStyle::Consistent => first,
        MarkStyle::Off => None,
    }
}

/// MD049 a MD050: stejná značka kurzívy / tučného písma. Uvnitř slova jen `*` (`_` by tam
/// zvýraznění neudělalo).
fn mark_style(a: &Analysis, style: MarkStyle, strong: bool) -> Edits {
    let width = if strong { 2 } else { 1 };
    let marks: Vec<&Range<usize>> = a
        .emphasis
        .iter()
        .filter(|(_, s)| *s == strong)
        .map(|(r, _)| r)
        .collect();
    let first = marks.first().and_then(|r| a.text[r.start..].chars().next());
    let Some(target) = mark_char(style, first) else {
        return Edits::default();
    };
    let mut replacements = Vec::new();
    for range in marks {
        let slice = &a.text[range.clone()];
        let Some(marker) = slice.chars().next() else {
            continue;
        };
        if marker == target || slice.len() < width * 2 + 1 {
            continue;
        }
        let run = |s: &str| s.chars().take_while(|c| *c == marker).count();
        let open = run(slice);
        let close = slice.chars().rev().take_while(|c| *c == marker).count();
        let before = a.text[..range.start].chars().next_back();
        let after = a.text[range.end..].chars().next();
        // `***text***` a sousední značky stejného druhu nechat být.
        if open != width || close != width || before == Some(marker) || after == Some(marker) {
            continue;
        }
        if target == '_'
            && (before.is_some_and(char::is_alphanumeric)
                || after.is_some_and(char::is_alphanumeric))
        {
            continue;
        }
        let mark = target.to_string().repeat(width);
        replacements.push((range.start..range.start + width, mark.clone()));
        replacements.push((range.end - width..range.end, mark));
    }
    to_edits(a, replacements)
}

pub(super) fn md049(a: &Analysis, rules: &LintRules) -> Edits {
    mark_style(a, rules.emphasis_style, false)
}

pub(super) fn md050(a: &Analysis, rules: &LintRules) -> Edits {
    mark_style(a, rules.strong_style, true)
}

/// Úseky prostého textu na jednom řádku mimo chráněná místa.
fn plain_runs(a: &Analysis) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    for run in &a.text_runs {
        let mut start = run.start;
        while start < run.end {
            let line = a.line_of(start);
            let line_end = (a.starts[line] + a.lines[line].len()).min(run.end);
            if line_end > start && !a.verbatim[line] && line >= a.body_line {
                runs.push(start..line_end);
            }
            start = line_end + 1;
        }
    }
    runs
}

/// MD037: mezery uvnitř značek zvýraznění (`** text **` → `**text**`). Jen když je uvnitř
/// slovo (písmeno) a značky stojí samostatně: `2 * 3 * 4` zůstane.
pub(super) fn md037(a: &Analysis, _: &LintRules) -> Edits {
    let mut replacements = Vec::new();
    for run in plain_runs(a) {
        let text = &a.text[run.clone()];
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let c = bytes[i];
            if c != b'*' && c != b'_' {
                i += 1;
                continue;
            }
            let len = bytes[i..].iter().take_while(|b| **b == c).count();
            let open_end = i + len;
            let before_ok =
                i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'\\';
            let spaces = bytes[open_end..].iter().take_while(|b| **b == b' ').count();
            if len > 3 || !before_ok || spaces == 0 || open_end + spaces >= bytes.len() {
                i = open_end;
                continue;
            }
            // Zavírací značka stejné délky, před ní mezera.
            let marker = &text[i..open_end];
            let Some(found) = text[open_end + spaces..].find(marker) else {
                i = open_end;
                continue;
            };
            let close = open_end + spaces + found;
            let close_len = bytes[close..].iter().take_while(|b| **b == c).count();
            let inner = &text[open_end..close];
            let after = bytes.get(close + len).copied();
            let after_ok = after.is_none_or(|b| !b.is_ascii_alphanumeric());
            let inner_trimmed = inner.trim_matches(' ');
            if close_len == len
                && after_ok
                && inner.ends_with(' ')
                && !inner_trimmed.is_empty()
                && inner_trimmed.chars().any(char::is_alphabetic)
                && !inner_trimmed.contains(c as char)
            {
                let start = run.start + open_end;
                replacements.push((start..run.start + close, inner_trimmed.to_owned()));
                i = close + len;
            } else {
                i = open_end;
            }
        }
    }
    to_edits(a, replacements)
}

/// Konec holé adresy od `start` v `text`: do mezery, bez interpunkce na konci a bez `)`, která
/// nemá pár.
fn url_end(text: &str, start: usize) -> usize {
    let mut end = text[start..]
        .find(|c: char| c.is_whitespace() || c == '<' || c == '>')
        .map_or(text.len(), |n| start + n);
    loop {
        let url = &text[start..end];
        let Some(last) = url.chars().next_back() else {
            break;
        };
        let unbalanced = last == ')' && url.matches('(').count() < url.matches(')').count();
        if matches!(
            last,
            '.' | ',' | ':' | ';' | '!' | '?' | '*' | '_' | '~' | '\'' | '"'
        ) || unbalanced
        {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn is_email_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

/// MD034: holou adresu a e-mail uzavřít do `<…>`.
pub(super) fn md034(a: &Analysis, _: &LintRules) -> Edits {
    let mut replacements = Vec::new();
    for run in plain_runs(a) {
        let text = &a.text[run.clone()];
        let mut found: Vec<Range<usize>> = Vec::new();
        for scheme in ["https://", "http://"] {
            for (at, _) in text.match_indices(scheme) {
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| {
                    c.is_alphanumeric()
                        || matches!(c, '<' | '(' | '[' | '/' | '"' | '\'' | '=' | ':')
                }) {
                    continue;
                }
                let end = url_end(text, at);
                if end > at + scheme.len() {
                    found.push(at..end);
                }
            }
        }
        for (at, _) in text.match_indices('@') {
            let local = text[..at]
                .char_indices()
                .rev()
                .take_while(|(_, c)| is_email_char(*c))
                .last()
                .map_or(at, |(i, _)| i);
            let domain_end = text[at + 1..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
                .map_or(text.len(), |n| at + 1 + n);
            let domain = text[at + 1..domain_end].trim_end_matches(['.', '-']);
            let end = at + 1 + domain.len();
            let before = text[..local].chars().next_back();
            let tld = domain.rsplit('.').next().unwrap_or("");
            if local == at
                || !domain.contains('.')
                || tld.len() < 2
                || !tld.chars().all(|c| c.is_ascii_alphabetic())
                || before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '<' | '/' | ':' | '@'))
                || text[local..at].starts_with('.')
            {
                continue;
            }
            found.push(local..end);
        }
        found.sort_by_key(|r| r.start);
        let mut last_end = 0;
        for range in found {
            if range.start < last_end {
                continue;
            }
            last_end = range.end;
            let url = &text[range.clone()];
            let before = text[..range.start].chars().next_back();
            let after = text[range.end..].chars().next();
            // `[https://…]` může být odkaz se štítkem; zpětné lomítko a `&` v `<…>` neplatí.
            if (before == Some('[') && after == Some(']'))
                || url.contains(['\\', '&', '<', '>', '`', '|'])
            {
                continue;
            }
            let absolute = run.start + range.start..run.start + range.end;
            if a.is_protected(&absolute) {
                continue;
            }
            replacements.push((absolute, format!("<{url}>")));
        }
    }
    to_edits(a, replacements)
}
