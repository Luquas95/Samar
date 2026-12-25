//! Úprava zdroje vzorce před rozborem: příkazy, které RaTeX nezná nebo chápe jinak než Samar,
//! a písmena, která má nakreslit záložní písmo.

use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;

use super::MathError;
use super::fonts::{self, Face};

/// Prostředí, která RaTeX čísluje; varianta s hvězdičkou je stejná bez čísel.
const NUMBERED: [&str; 4] = ["equation", "align", "alignat", "gather"];

/// Příkazy, které RaTeX zná jen v textu; dřív fungovaly i přímo ve vzorci (`90\textdegree`).
const TEXT_ONLY: [&str; 29] = [
    "AE",
    "O",
    "OE",
    "ae",
    "i",
    "j",
    "o",
    "oe",
    "ss",
    "textasciicircum",
    "textasciitilde",
    "textbackslash",
    "textbar",
    "textbardbl",
    "textbraceleft",
    "textbraceright",
    "textdagger",
    "textdaggerdbl",
    "textdegree",
    "textellipsis",
    "textemdash",
    "textendash",
    "textgreater",
    "textless",
    "textquotedblleft",
    "textquotedblright",
    "textquoteleft",
    "textquoteright",
    "textsterling",
];

/// Neviditelné znaky z kopírovaného textu, pro které nemá smysl hledat glyf.
fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{ad}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2060}'..='\u{2064}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
    )
}

/// Připraví zdroj pro RaTeX:
///
/// - `\label`, `\tag`, `\nonumber` a `\notag` vypustí a číslovaná prostředí převede na varianty
///   s hvězdičkou, čísla rovnic Samar nesází,
/// - `\newcommand` a `\renewcommand` převede na `\providecommand`: ten v RaTeXu jako jediný
///   nehlásí chybu ani u jména, které už existuje, ani u nového, a definice uživatele vyhraje,
/// - přeloží několik příkazů, které RaTeX nezná (`\lcm`, `\ref`, `\big{(}`, [`TEXT_ONLY`]),
/// - písmena s diakritikou a znaky mimo písma KaTeXu převede pro záložní písmo
///   ([`fonts::encode`]) v řezu podle okolního příkazu (`\textbf`, `\textit`…).
pub(super) fn prepare(latex: &str) -> Result<String, MathError> {
    // Skládací znaky pro symboly (U+20D7 a další) by RaTeX beze slova vynechal.
    let lost = |ch: &char| fonts::is_private(*ch) || matches!(ch, '\u{20d0}'..='\u{20ff}');
    if let Some(ch) = latex.chars().find(lost) {
        return Err(MathError::missing_glyph(ch));
    }
    let chars: Vec<char> = latex.nfc().filter(|ch| !is_invisible(*ch)).collect();
    let mut out = String::with_capacity(latex.len());
    // Řez v každé otevřené skupině a řez, který příkaz určil pro následující argument.
    let mut faces = vec![Face::Regular];
    let mut pending = None;
    let mut defined = HashSet::new();
    let mut at = 0;
    while let Some(&ch) = chars.get(at) {
        let current = faces.last().copied().unwrap_or(Face::Regular);
        match ch {
            '%' => {
                let end = chars[at..].iter().position(|ch| *ch == '\n');
                let end = end.map_or(chars.len(), |len| at + len + 1);
                out.extend(&chars[at..end]);
                at = end;
            }
            '\\' => {
                let end = command_end(&chars, at);
                let name: String = chars[at + 1..end].iter().collect();
                pending = None;
                at = if defined.contains(&name) {
                    out.extend(&chars[at..end]);
                    end
                } else if DEFINITIONS.contains(&name.as_str()) {
                    definition(&chars, at, end, &mut out, &mut defined)?
                } else {
                    command(&chars, at, end, &name, &mut out)
                };
                match name.as_str() {
                    "bf" => set_last(&mut faces, Face::Bold),
                    "it" => set_last(&mut faces, Face::Italic),
                    "rm" | "sf" | "tt" => set_last(&mut faces, Face::Regular),
                    _ => pending = argument_face(&name),
                }
            }
            '{' => {
                faces.push(pending.take().unwrap_or(current));
                out.push(ch);
                at += 1;
            }
            '}' => {
                if faces.len() > 1 {
                    faces.pop();
                }
                out.push(ch);
                at += 1;
            }
            _ => {
                let face = if ch.is_whitespace() {
                    current
                } else {
                    pending.take().unwrap_or(current)
                };
                out.push(fonts::encode(ch, face));
                at += 1;
            }
        }
    }
    Ok(out)
}

fn set_last(faces: &mut [Face], face: Face) {
    if let Some(last) = faces.last_mut() {
        *last = face;
    }
}

/// Řez argumentu příkazu pro písmo; `None` u ostatních příkazů.
fn argument_face(name: &str) -> Option<Face> {
    match name {
        "textbf" | "mathbf" | "boldsymbol" | "bm" | "bold" => Some(Face::Bold),
        "textit" | "mathit" | "emph" => Some(Face::Italic),
        "text" | "textrm" | "textnormal" | "textup" | "textmd" | "textsf" | "texttt" | "mathrm"
        | "mathsf" | "mathtt" | "mbox" | "hbox" => Some(Face::Regular),
        _ => None,
    }
}

/// Příkazy, které definují jiný příkaz.
const DEFINITIONS: [&str; 7] = [
    "newcommand",
    "renewcommand",
    "providecommand",
    "def",
    "gdef",
    "edef",
    "let",
];

/// Zapíše začátek definice i se jménem definovaného příkazu, které si zapamatuje: od té chvíle
/// patří uživateli a [`command`] ho neupravuje.
fn definition(
    chars: &[char],
    start: usize,
    end: usize,
    out: &mut String,
    defined: &mut HashSet<String>,
) -> Result<usize, MathError> {
    let mut at = end;
    if chars[start..end].ends_with(&['c', 'o', 'm', 'm', 'a', 'n', 'd']) {
        out.push_str(r"\providecommand");
        if chars.get(at) == Some(&'*') {
            at += 1;
        }
    } else {
        out.extend(&chars[start..end]);
    }
    let mut name = skip_spaces(chars, at);
    let braced = chars.get(name) == Some(&'{');
    if braced {
        name = skip_spaces(chars, name + 1);
    }
    if chars.get(name) != Some(&'\\') {
        return Ok(at);
    }
    let mut next = command_end(chars, name);
    defined.insert(chars[name + 1..next].iter().collect());
    if braced && chars.get(skip_spaces(chars, next)) == Some(&'}') {
        next = skip_spaces(chars, next) + 1;
    }
    // `[2][x]`: RaTeX by výchozí hodnotu vzal jako tělo příkazu a vysázel nesmysl.
    let count = skip_spaces(chars, next);
    if chars.get(count) == Some(&'[')
        && let Some(len) = chars[count..].iter().position(|ch| *ch == ']')
        && chars.get(skip_spaces(chars, count + len + 1)) == Some(&'[')
    {
        return Err(MathError(
            "vlastní příkaz s výchozí hodnotou argumentu není podporovaný".to_owned(),
        ));
    }
    out.extend(&chars[at..next]);
    Ok(next)
}

/// Zapíše příkaz `name` na pozici `start..end` a vrátí, odkud se má pokračovat.
fn command(chars: &[char], start: usize, end: usize, name: &str, out: &mut String) -> usize {
    match name {
        "label" | "tag" => {
            let star = if name == "tag" && chars.get(end) == Some(&'*') {
                end + 1
            } else {
                end
            };
            // Mezera místo příkazu, jinak by `\alpha\label{a}b` splynulo na `\alphab`.
            if let Some(next) = argument_end(chars, star) {
                out.push(' ');
                return next;
            }
        }
        "nonumber" | "notag" => {
            out.push(' ');
            return end;
        }
        "lcm" => {
            out.push_str(r"\operatorname{lcm}");
            return end;
        }
        "textperthousand" => {
            out.push('‰');
            return end;
        }
        "textdollarsign" => {
            out.push_str(r"\$");
            return end;
        }
        "ref" | "eqref" => {
            if let Some((content, next)) = group(chars, end) {
                let content: String = content
                    .chars()
                    .map(|ch| fonts::encode(ch, Face::Regular))
                    .collect();
                let content = content.replace('_', r"\_");
                out.push_str(&if name == "ref" {
                    format!(r"{{\text{{{content}}}}}")
                } else {
                    format!(r"{{\text{{({content})}}}}")
                });
                return next;
            }
        }
        _ if TEXT_ONLY.contains(&name) => {
            out.push_str(&format!(r"{{\text{{\{name}}}}}"));
            return end;
        }
        _ if name
            .trim_end_matches(['l', 'm', 'r'])
            .eq_ignore_ascii_case("big")
            || name
                .trim_end_matches(['l', 'm', 'r'])
                .eq_ignore_ascii_case("bigg") =>
        {
            // RaTeX chce závorku bez obalu: `\big(`, ne `\big{(}`.
            if let Some((content, next)) = group(chars, end) {
                out.push_str(&format!("\\{name}{}", content.trim()));
                return next;
            }
        }
        "begin" | "end" => {
            if let Some((environment, close)) = group(chars, end) {
                let environment = environment.trim();
                let star = if NUMBERED.contains(&environment) {
                    "*"
                } else {
                    ""
                };
                out.push_str(&format!("\\{name}{{{environment}{star}}}"));
                return close;
            }
        }
        "verb" => {
            let delimiter = if chars.get(end) == Some(&'*') {
                end + 1
            } else {
                end
            };
            let close = chars.get(delimiter).and_then(|open| {
                let rest = &chars[delimiter + 1..];
                Some(delimiter + 2 + rest.iter().position(|ch| ch == open)?)
            });
            if let Some(close) = close {
                out.extend(
                    chars[start..close]
                        .iter()
                        .map(|ch| fonts::encode(*ch, Face::Regular)),
                );
                return close;
            }
        }
        _ => {}
    }
    out.extend(&chars[start..end]);
    end
}

/// Konec příkazu, který začíná zpětným lomítkem na pozici `start`.
fn command_end(chars: &[char], start: usize) -> usize {
    let letters = chars[start + 1..]
        .iter()
        .take_while(|ch| ch.is_ascii_alphabetic() || **ch == '@')
        .count();
    (start + 1 + letters.max(1)).min(chars.len())
}

fn skip_spaces(chars: &[char], start: usize) -> usize {
    let spaces = chars[start..].iter().take_while(|ch| ch.is_whitespace());
    start + spaces.count()
}

/// Obsah skupiny ve složených závorkách za pozicí `start` a pozice za ní.
fn group(chars: &[char], start: usize) -> Option<(String, usize)> {
    let open = skip_spaces(chars, start);
    if chars.get(open) != Some(&'{') {
        return None;
    }
    let end = argument_end(chars, open)?;
    Some((chars[open + 1..end - 1].iter().collect(), end))
}

/// Konec argumentu (skupiny ve složených závorkách, příkazu nebo znaku) za pozicí `start`;
/// `None`, když argument chybí nebo není uzavřený.
fn argument_end(chars: &[char], start: usize) -> Option<usize> {
    let start = skip_spaces(chars, start);
    match chars.get(start)? {
        '}' => None,
        '\\' => Some(command_end(chars, start)),
        '{' => {
            let mut depth = 0usize;
            let mut at = start;
            while let Some(ch) = chars.get(at) {
                match ch {
                    '\\' => at += 1,
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(at + 1);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
            None
        }
        _ => Some(start + 1),
    }
}
