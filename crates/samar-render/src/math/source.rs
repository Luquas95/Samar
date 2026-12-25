//! Úprava zdroje vzorce před rozborem: příkazy, které RaTeX nezná nebo chápe jinak než Samar,
//! a písmena, která má nakreslit záložní písmo.

use std::collections::{HashMap, HashSet};

use ratex_layout::samar::{COLUMNS, INTERTEXT, JOT, KEEP_GAP, MULTLINE, REPLACE_GAP, VLINE};
use unicode_normalization::UnicodeNormalization;

use super::fonts::{self, Face};
use super::{MathError, colors};

/// Nejdelší upravený zdroj v bajtech: výchozí hodnoty vlastních příkazů se dosazují už tady
/// a vnořené by jinak rostly bez omezení.
const MAX_PREPARED: usize = 200_000;
/// Nejvíc sloupců tabulky `array` po rozepsání `*{n}{…}`.
const MAX_COLUMNS: usize = 200;

/// Prostředí, která RaTeX čísluje; varianta s hvězdičkou je stejná bez čísel.
const NUMBERED: [&str; 4] = ["equation", "align", "alignat", "gather"];

/// Operátory, které RaTeX ani základní LaTeX nemají, ale v poznámkách se používají bez definice.
const OPERATORS: [&str; 16] = [
    "arccotg", "arcosh", "arcoth", "arsinh", "artanh", "csch", "diag", "grad", "lcm", "rank",
    "rot", "sech", "sgn", "sign", "supp", "tr",
];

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
/// - `\label`, `\tag`, `\nonumber`, `\notag` a `\vspace` vypustí a číslovaná prostředí převede na
///   varianty s hvězdičkou, čísla rovnic Samar nesází,
/// - `\newcommand` a `\renewcommand` převede na `\providecommand`: ten v RaTeXu jako jediný
///   nehlásí chybu ani u jména, které už existuje, ani u nového, a definice uživatele vyhraje;
///   výchozí hodnotu argumentu dosadí sám,
/// - přeloží několik příkazů, které RaTeX nezná ([`OPERATORS`], `\ref`, `\big{(}`, [`TEXT_ONLY`],
///   `\DeclareMathOperator`) a jména barev ([`colors`]),
/// - `@{…}` v `array`, `\vline`, `\intertext`, `multline` a `eqnarray` vyznačí značkami pro
///   upravenou kopii `ratex-layout` (`ratex_layout::samar`),
/// - písmena s diakritikou a znaky mimo písma KaTeXu převede pro záložní písmo
///   ([`fonts::encode`]) v řezu podle okolního příkazu (`\textbf`, `\textit`…).
pub(super) fn prepare(latex: &str) -> Result<String, MathError> {
    // Skládací znaky pro symboly (U+20D7 a další) by RaTeX beze slova vynechal.
    let lost = |ch: &char| fonts::is_private(*ch) || matches!(ch, '\u{20d0}'..='\u{20ff}');
    if let Some(ch) = latex.chars().find(lost) {
        return Err(MathError::missing_glyph(ch));
    }
    let chars: Vec<char> = latex.nfc().filter(|ch| !is_invisible(*ch)).collect();
    Translator::default().translate(&chars, Face::Regular)
}

/// Co se při průchodu zdrojem ví o příkazech uživatele a o prostředích.
#[derive(Default)]
struct Translator {
    /// Příkazy, které definoval uživatel; ty se neupravují.
    defined: HashSet<String>,
    /// Výchozí hodnoty nepovinného argumentu příkazů uživatele (už upravené).
    defaults: HashMap<String, String>,
    /// Hloubka vnoření prostředí.
    environments: usize,
    /// Značky, které patří na začátek první buňky tabulky, až za úvodní `\hline`.
    marks: Option<String>,
}

impl Translator {
    fn translate(&mut self, chars: &[char], face: Face) -> Result<String, MathError> {
        let mut out = String::with_capacity(chars.len());
        // Řez v každé otevřené skupině a řez, který příkaz určil pro následující argument.
        let mut faces = vec![face];
        let mut pending = None;
        let mut at = 0;
        while let Some(&ch) = chars.get(at) {
            if out.len() > MAX_PREPARED {
                return Err(MathError(
                    "vzorec je po dosazení příkazů příliš dlouhý".into(),
                ));
            }
            let current = faces.last().copied().unwrap_or(Face::Regular);
            if ch != '%' && !ch.is_whitespace() && !starts_with_line(chars, at) {
                out.extend(self.marks.take());
            }
            match ch {
                '%' => {
                    let end = chars[at..].iter().position(|ch| *ch == '\n');
                    let end = end.map_or(chars.len(), |len| at + len + 1);
                    out.extend(&chars[at..end]);
                    at = end;
                }
                '\\' => {
                    let end = command_end(chars, at);
                    let name: String = chars[at + 1..end].iter().collect();
                    pending = None;
                    at = if self.defined.contains(&name) && !is_definition(&name) {
                        out.extend(&chars[at..end]);
                        self.default_argument(chars, end, &name, current, &mut out)?
                    } else if is_definition(&name) {
                        self.definition(chars, at, end, current, &mut out)?
                    } else {
                        self.command(chars, at, end, &name, &mut out)?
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

    /// Za příkaz uživatele s nepovinným argumentem doplní `[x]` nebo výchozí hodnotu jako
    /// obyčejný první argument.
    fn default_argument(
        &mut self,
        chars: &[char],
        end: usize,
        name: &str,
        face: Face,
        out: &mut String,
    ) -> Result<usize, MathError> {
        if !self.defaults.contains_key(name) {
            return Ok(end);
        }
        if let Some((content, next)) = brackets(chars, end) {
            let content = self.translate(content, face)?;
            out.push_str(&format!("{{{content}}}"));
            return Ok(next);
        }
        if let Some(default) = self.defaults.get(name) {
            out.push_str(&format!("{{{default}}}"));
        }
        Ok(end)
    }

    /// Zapíše začátek definice i se jménem definovaného příkazu, které si zapamatuje: od té
    /// chvíle patří uživateli a [`Self::command`] ho neupravuje.
    fn definition(
        &mut self,
        chars: &[char],
        start: usize,
        end: usize,
        face: Face,
        out: &mut String,
    ) -> Result<usize, MathError> {
        let command: String = chars[start + 1..end].iter().collect();
        let latex = command.ends_with("command");
        let operator = command == "DeclareMathOperator";
        let star = (latex || operator) && chars.get(end) == Some(&'*');
        let mut at = end + usize::from(star);
        if latex || operator {
            out.push_str(r"\providecommand");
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
        let name: String = chars[name + 1..next].iter().collect();
        if braced && chars.get(skip_spaces(chars, next)) == Some(&'}') {
            next = skip_spaces(chars, next) + 1;
        }
        out.extend(&chars[at..next]);
        at = next;
        self.defaults.remove(&name);
        if operator {
            if let Some((body, next)) = group(chars, at) {
                let body = self.translate(body, Face::Regular)?;
                let star = if star { "*" } else { "" };
                out.push_str(&format!(r"{{\operatorname{star}{{{body}}}}}"));
                at = next;
            }
        } else if let Some((_, count)) = brackets(chars, at)
            && let Some((default, next)) = brackets(chars, count)
        {
            // `[2][x]`: RaTeX by výchozí hodnotu vzal jako tělo příkazu a vysázel nesmysl.
            let default = self.translate(default, face)?;
            self.defaults.insert(name.clone(), default);
            out.extend(&chars[at..count]);
            at = next;
        }
        self.defined.insert(name);
        Ok(at)
    }

    /// Zapíše příkaz `name` na pozici `start..end` a vrátí, odkud se má pokračovat.
    fn command(
        &mut self,
        chars: &[char],
        start: usize,
        end: usize,
        name: &str,
        out: &mut String,
    ) -> Result<usize, MathError> {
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
                    return Ok(next);
                }
            }
            "nonumber" | "notag" => {
                out.push(' ');
                return Ok(end);
            }
            "vspace" => {
                // Svislá mezera uprostřed vzorce nemá v LaTeXu na sazbu vzorce vliv.
                let star = end + usize::from(chars.get(end) == Some(&'*'));
                if let Some((_, next)) = group(chars, star) {
                    out.push(' ');
                    return Ok(next);
                }
            }
            "vline" if self.environments > 0 => {
                out.push(VLINE);
                return Ok(end);
            }
            "intertext" | "shortintertext" if self.environments > 0 => {
                if let Some((text, next)) = group(chars, end) {
                    let text = self.translate(text, Face::Regular)?;
                    out.push_str(&format!(r"{INTERTEXT}{{\text{{{text}}}}}\\ "));
                    return Ok(next);
                }
            }
            "color" | "textcolor" | "colorbox" | "fcolorbox" => {
                if let Some((arguments, next)) = color_arguments(chars, end, name) {
                    out.push_str(&format!("\\{name}{arguments}"));
                    return Ok(next);
                }
            }
            _ if OPERATORS.contains(&name) => {
                out.push_str(&format!(r"\operatorname{{{name}}}"));
                return Ok(end);
            }
            "textperthousand" => {
                out.push('‰');
                return Ok(end);
            }
            "textdollarsign" => {
                out.push_str(r"\$");
                return Ok(end);
            }
            "ref" | "eqref" => {
                if let Some((content, next)) = group(chars, end) {
                    let content: String = content
                        .iter()
                        .map(|ch| fonts::encode(*ch, Face::Regular))
                        .collect();
                    let content = content.replace('_', r"\_");
                    out.push_str(&if name == "ref" {
                        format!(r"{{\text{{{content}}}}}")
                    } else {
                        format!(r"{{\text{{({content})}}}}")
                    });
                    return Ok(next);
                }
            }
            _ if TEXT_ONLY.contains(&name) => {
                out.push_str(&format!(r"{{\text{{\{name}}}}}"));
                return Ok(end);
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
                    out.push_str(&format!("\\{name}{}", text(content).trim()));
                    return Ok(next);
                }
            }
            "begin" => {
                if let Some((environment, next)) = group(chars, end) {
                    self.environments += 1;
                    return self.begin(chars, next, text(environment).trim(), out);
                }
            }
            "end" => {
                if let Some((environment, next)) = group(chars, end) {
                    self.environments = self.environments.saturating_sub(1);
                    let environment = environment_name(text(environment).trim());
                    out.push_str(&format!(r"\end{{{environment}}}"));
                    return Ok(next);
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
                    return Ok(close);
                }
            }
            _ => {}
        }
        out.extend(&chars[start..end]);
        Ok(end)
    }

    /// Zapíše začátek prostředí; `next` je pozice za jeho jménem.
    fn begin(
        &mut self,
        chars: &[char],
        next: usize,
        environment: &str,
        out: &mut String,
    ) -> Result<usize, MathError> {
        let mut next = next;
        out.push_str(&format!(r"\begin{{{}}}", environment_name(environment)));
        match environment {
            "multline" | "multline*" => self.marks = Some(MULTLINE.to_string()),
            // Kolem prostředního sloupce je mezera jako kolem relace, ne jako mezi sloupci.
            "eqnarray" | "eqnarray*" => {
                out.push_str("{rcl}");
                self.marks = Some(format!(
                    r"{JOT}{COLUMNS}{{{REPLACE_GAP}}}{{{REPLACE_GAP}\;}}{{{REPLACE_GAP}\;}}{{{REPLACE_GAP}}}"
                ));
            }
            "array" | "darray" => {
                // Svislé umístění `[t]` celé tabulky se nesází.
                if let Some((_, after)) = brackets(chars, next) {
                    next = after;
                }
                if let Some((columns, after)) = group(chars, next)
                    && let Some(columns) = Columns::parse(columns)
                {
                    out.push_str(&format!("{{{}}}", columns.simple));
                    if columns.boundaries.iter().any(Option::is_some) {
                        self.marks = Some(self.column_marks(&columns.boundaries)?);
                    }
                    next = after;
                }
            }
            _ => {}
        }
        Ok(next)
    }

    fn column_marks(&mut self, boundaries: &[Option<Between>]) -> Result<String, MathError> {
        let mut marks = COLUMNS.to_string();
        for boundary in boundaries {
            marks.push('{');
            if let Some(Between { keep_gap, body }) = boundary {
                marks.push(if *keep_gap { KEEP_GAP } else { REPLACE_GAP });
                marks.push_str(&self.translate(body, Face::Regular)?);
            }
            marks.push('}');
        }
        Ok(marks)
    }
}

/// Jméno, pod kterým prostředí zná RaTeX; čísla rovnic Samar nesází.
fn environment_name(name: &str) -> String {
    match name {
        "multline" | "multline*" => "gather*".to_owned(),
        "eqnarray" | "eqnarray*" => "darray".to_owned(),
        "flalign" | "flalign*" => "align*".to_owned(),
        _ if NUMBERED.contains(&name) => format!("{name}*"),
        _ => name.to_owned(),
    }
}

/// Obsah mezi sloupci: `@{…}`, nebo `!{…}`, které nechává i mezery.
#[derive(Clone, Default)]
struct Between {
    keep_gap: bool,
    body: Vec<char>,
}

/// Předpis sloupců `array`.
struct Columns {
    /// Část, kterou umí RaTeX: `l`, `c`, `r`, `|` a `:`.
    simple: String,
    /// Obsah na rozhraních sloupců, o jedno víc než sloupců.
    boundaries: Vec<Option<Between>>,
}

impl Columns {
    /// `None`, když předpis obsahuje něco neznámého; chybu pak ohlásí RaTeX.
    fn parse(spec: &[char]) -> Option<Self> {
        let mut simple = String::new();
        let mut boundaries: Vec<Option<Between>> = vec![None];
        // Zbytek předpisu pozpátku, `*{n}{…}` se do něj rozepíše.
        let mut rest: Vec<char> = spec.iter().rev().copied().collect();
        while let Some(ch) = rest.pop() {
            match ch {
                'l' | 'c' | 'r' => {
                    simple.push(ch);
                    boundaries.push(None);
                }
                // Sloupec s danou šířkou: text se nezalamuje, zůstane zarovnaný vlevo.
                'p' | 'm' | 'b' => {
                    pop_group(&mut rest)?;
                    simple.push('l');
                    boundaries.push(None);
                }
                '|' | ':' => simple.push(ch),
                '@' | '!' => {
                    let body = pop_group(&mut rest)?;
                    let last = boundaries.last_mut()?.get_or_insert_with(|| Between {
                        keep_gap: true,
                        body: Vec::new(),
                    });
                    last.keep_gap &= ch == '!';
                    last.body.extend(body);
                }
                '*' => {
                    let count = text(&pop_group(&mut rest)?).trim().parse::<usize>().ok()?;
                    let body = pop_group(&mut rest)?;
                    if count.checked_mul(body.len())? > MAX_COLUMNS {
                        return None;
                    }
                    for _ in 0..count {
                        rest.extend(body.iter().rev());
                    }
                }
                _ if ch.is_whitespace() => {}
                _ => return None,
            }
            if boundaries.len() > MAX_COLUMNS || rest.len() > spec.len() + MAX_COLUMNS {
                return None;
            }
        }
        Some(Self { simple, boundaries })
    }
}

/// Odebere z konce obráceného předpisu argument: skupinu, nebo jeden znak.
fn pop_group(rest: &mut Vec<char>) -> Option<Vec<char>> {
    let chars: Vec<char> = rest.iter().rev().copied().collect();
    let start = skip_spaces(&chars, 0);
    let end = argument_end(&chars, start)?;
    rest.truncate(chars.len() - end);
    Some(match group(&chars, start) {
        Some((content, _)) => content.to_vec(),
        None => chars[start..end].to_vec(),
    })
}

/// Argumenty příkazu pro barvu převedené na zápis, kterému RaTeX rozumí; `None`, když je
/// rozumí sám nebo barvu nezná ani Samar.
fn color_arguments(chars: &[char], end: usize, name: &str) -> Option<(String, usize)> {
    let (model, mut at) = match brackets(chars, end) {
        Some((model, next)) => (Some(text(model)), next),
        None => (None, end),
    };
    let mut arguments = String::new();
    let mut changed = false;
    for _ in 0..if name == "fcolorbox" { 2 } else { 1 } {
        let (value, next) = group(chars, at)?;
        let value = text(value);
        let hex = colors::hex(model.as_deref(), value.trim());
        changed |= hex.is_some();
        arguments.push_str(&format!("{{{}}}", hex.unwrap_or(value)));
        at = next;
    }
    changed.then_some((arguments, at))
}

/// Je na pozici vodorovná čára tabulky? Ta musí zůstat před značkami první buňky.
fn starts_with_line(chars: &[char], at: usize) -> bool {
    chars[at] == '\\' && {
        let name: String = chars[at + 1..command_end(chars, at)].iter().collect();
        name == "hline" || name == "hdashline"
    }
}

fn is_definition(name: &str) -> bool {
    DEFINITIONS.contains(&name)
}

fn text(chars: &[char]) -> String {
    chars.iter().collect()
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
const DEFINITIONS: [&str; 8] = [
    "DeclareMathOperator",
    "newcommand",
    "renewcommand",
    "providecommand",
    "def",
    "gdef",
    "edef",
    "let",
];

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
fn group(chars: &[char], start: usize) -> Option<(&[char], usize)> {
    let open = skip_spaces(chars, start);
    if chars.get(open) != Some(&'{') {
        return None;
    }
    let end = argument_end(chars, open)?;
    Some((&chars[open + 1..end - 1], end))
}

/// Obsah hranatých závorek za pozicí `start` a pozice za nimi; `]` ve skupině je nekončí.
fn brackets(chars: &[char], start: usize) -> Option<(&[char], usize)> {
    let open = skip_spaces(chars, start);
    if chars.get(open) != Some(&'[') {
        return None;
    }
    let mut at = skip_spaces(chars, open + 1);
    while *chars.get(at)? != ']' {
        at = skip_spaces(chars, argument_end(chars, at)?);
    }
    Some((&chars[open + 1..at], at + 1))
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
