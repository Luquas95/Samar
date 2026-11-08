//! Řádkový lexer pro konfigurační formáty, které balík syntectu nezná: ini, toml a env.
//! Nemá stav mezi řádky (víceřádkové řetězce toml se neřeší).

use std::ops::Range;

use super::Token;

/// Rodina formátu; liší se komentáři a tím, co je hodnota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    /// `[sekce]`, `klíč = hodnota`, komentáře `;` a `#`; hodnota je řetězec.
    Ini,
    /// Jako ini, ale hodnoty mají typy (čísla, logické hodnoty, pole).
    Toml,
    /// `KLÍČ=hodnota` a `export KLÍČ=hodnota`, komentáře `#`.
    Env,
}

/// Úseky řádku s druhem; zbytek zůstane obyčejný text.
pub(super) fn line(dialect: Dialect, line: &str) -> Vec<(Range<usize>, Token)> {
    let start = line.len() - line.trim_start().len();
    let body = &line[start..];
    let mut out = Vec::new();
    if body.is_empty() {
        return out;
    }
    if body.starts_with('#') || (dialect != Dialect::Env && body.starts_with(';')) {
        out.push((start..line.len(), Token::Comment));
        return out;
    }
    if dialect != Dialect::Env && body.starts_with('[') {
        let opening = body.bytes().take_while(|b| *b == b'[').count();
        let closing = body[opening..]
            .find(']')
            .map_or(body.len(), |i| opening + i + 1);
        let end = closing + body[closing..].bytes().take_while(|b| *b == b']').count();
        out.push((start..start + end, Token::Type));
        value(dialect, line, start + end, &mut out);
        return out;
    }
    match body.find('=') {
        Some(eq) => {
            let key_text = body[..eq].trim_end();
            let mut key = start..start + key_text.len();
            if dialect == Dialect::Env
                && let Some(rest) = key_text.strip_prefix("export ")
            {
                out.push((start..start + "export".len(), Token::Keyword));
                key.start = key.end - rest.trim_start().len();
            }
            if key.start < key.end {
                out.push((key, Token::Property));
            }
            out.push((start + eq..start + eq + 1, Token::Operator));
            value(dialect, line, start + eq + 1, &mut out);
        }
        None if dialect == Dialect::Env => {
            // `export KLÍČ` bez hodnoty.
            let name = body.strip_prefix("export ").map_or(0, |rest| {
                "export ".len() + rest.len() - rest.trim_start().len()
            });
            if name > 0 {
                out.push((start..start + "export".len(), Token::Keyword));
            }
            out.push((start + name..line.len(), Token::Property));
        }
        None => value(dialect, line, start, &mut out),
    }
    out
}

/// Hodnota od `from` do konce řádku.
fn value(dialect: Dialect, line: &str, from: usize, out: &mut Vec<(Range<usize>, Token)>) {
    let bytes = line.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte.is_ascii_whitespace() || matches!(byte, b',' | b'[' | b']' | b'{' | b'}') {
            i += 1;
            continue;
        }
        let word_start = i;
        // Komentář začíná `#` (u ini i `;`) na začátku slova.
        if byte == b'#' || (byte == b';' && dialect == Dialect::Ini) {
            out.push((i..line.len(), Token::Comment));
            return;
        }
        if byte == b'"' || byte == b'\'' {
            i += 1;
            while i < bytes.len() && bytes[i] != byte {
                // Escape platí jen v dvojitých uvozovkách.
                i += if bytes[i] == b'\\' && byte == b'"' {
                    2
                } else {
                    1
                };
            }
            i = (i + 1).min(line.len());
            out.push((word_start..i, Token::String));
            continue;
        }
        if byte == b'$' && dialect != Dialect::Toml {
            i += 1;
            if bytes.get(i) == Some(&b'{') {
                i = line[i..].find('}').map_or(line.len(), |end| i + end + 1);
            } else {
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            out.push((word_start..i, Token::Variable));
            continue;
        }
        // Slovo do mezery, čárky, závorky nebo `=` (klíč v inline tabulce).
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && !matches!(bytes[i], b',' | b'[' | b']' | b'{' | b'}' | b'=')
        {
            i += 1;
        }
        if i == word_start {
            i += 1;
            continue;
        }
        let word = &line[word_start..i];
        match word_token(dialect, word) {
            Some(token) => out.push((word_start..i, token)),
            None if dialect == Dialect::Toml => {}
            None => {
                // Neuvozená hodnota ini a env je řetězec; pokračuje do komentáře.
                let end = unquoted_end(dialect, line, word_start);
                out.push((word_start..end, Token::String));
                i = end;
            }
        }
    }
}

/// Konec neuvozené hodnoty: před komentářem (` #`, u ini i ` ;`) nebo na konci řádku.
fn unquoted_end(dialect: Dialect, line: &str, from: usize) -> usize {
    let mut previous_space = false;
    for (offset, c) in line[from..].char_indices() {
        let comment = c == '#' || (c == ';' && dialect == Dialect::Ini);
        if comment && previous_space {
            return from + line[from..from + offset].trim_end().len();
        }
        if c == '$' && offset > 0 {
            return from + offset;
        }
        previous_space = c.is_whitespace();
    }
    from + line[from..].trim_end().len()
}

/// Číslo nebo logická hodnota; jiné slovo je `None`.
fn word_token(dialect: Dialect, word: &str) -> Option<Token> {
    let digits = word.strip_prefix(['+', '-']).unwrap_or(word);
    let number = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-' | '+'));
    if number {
        return Some(Token::Number);
    }
    let constants: &[&str] = match dialect {
        Dialect::Toml => &["true", "false", "inf", "nan"],
        Dialect::Ini | Dialect::Env => &["true", "false", "yes", "no", "on", "off", "null"],
    };
    constants
        .iter()
        .any(|constant| word.eq_ignore_ascii_case(constant))
        .then_some(Token::Constant)
}
