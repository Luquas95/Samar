//! Zvýraznění syntaxe uvnitř ohrazených bloků kódu (` ```rust `). Jazyky z balíku syntectu
//! (bash, yaml, js, html, rust, php…) rozebírá jeho parser po řádcích; mezi řádky se přenáší
//! [`Code`] (stav parseru), takže po úpravě stačí přepočítat změněné řádky ([`Highlighter`]).
//! Formáty bez gramatiky v balíku (ini, toml, env) má na starosti jednoduchý řádkový lexer.
//!
//! Modul vrací jen [`Token`]: jaký druh kódu úsek je. Barvu mu dává aplikace z motivu.
//!
//! [`Highlighter`]: crate::Highlighter

mod config;

use std::ops::Range;
use std::sync::{Arc, OnceLock};

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};

use config::Dialect;

/// Druh úseku kódu pro obarvení.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Keyword,
    Function,
    Type,
    Constant,
    Number,
    String,
    Comment,
    Operator,
    /// Klíč, atribut, vlastnost.
    Property,
    Variable,
}

/// Řádky delší než tohle se nezvýrazňují (regulární výrazy gramatik by zbytečně zdržovaly).
const MAX_LINE: usize = 4000;

/// Stav zvýraznění uvnitř bloku kódu na konci řádku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    engine: Engine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Engine {
    Syntax {
        parse: Arc<ParseState>,
        scopes: Arc<ScopeStack>,
    },
    Config(Dialect),
}

/// Jazyk z informačního řetězce ohrady (` ```rust title="x" ` → `rust`), malými písmeny.
pub fn language(info: &str) -> Option<String> {
    let word = info.split_whitespace().next()?;
    // `{.rust}` a `{rust}` (pandoc) i `rust{…}`.
    let word = word.trim_start_matches(['{', '.']);
    let word = word.split(['{', '}', ',', '=']).next().unwrap_or(word);
    (!word.is_empty()).then(|| word.to_lowercase())
}

impl Code {
    /// Stav na začátku bloku s daným informačním řetězcem, nebo `None`, když jazyk neznáme.
    pub fn for_info(info: &str) -> Option<Self> {
        let language = language(info)?;
        let engine = match language.as_str() {
            "ini" | "cfg" | "conf" | "properties" | "desktop" | "editorconfig" => {
                Engine::Config(Dialect::Ini)
            }
            "toml" => Engine::Config(Dialect::Toml),
            "env" | "dotenv" | "envfile" => Engine::Config(Dialect::Env),
            other => {
                let syntax = syntax_for(other)?;
                Engine::Syntax {
                    parse: Arc::new(ParseState::new(syntax)),
                    scopes: Arc::new(ScopeStack::new()),
                }
            }
        };
        Some(Self { engine })
    }

    /// Rozebere řádek kódu (bez konce řádku): úseky s druhem a stav pro další řádek.
    pub fn line(&self, line: &str) -> (Vec<(Range<usize>, Token)>, Self) {
        match &self.engine {
            Engine::Config(dialect) => (config::line(*dialect, line), self.clone()),
            Engine::Syntax { parse, scopes } => {
                let (tokens, parse, scopes) = syntax_line(parse, scopes, line);
                let engine = Engine::Syntax {
                    parse: Arc::new(parse),
                    scopes: Arc::new(scopes),
                };
                (tokens, Self { engine })
            }
        }
    }
}

fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// Gramatika pro jazyk z ohrady: nejdřív zkratky a pojmenování, které balík nezná, pak
/// název nebo přípona souboru.
fn syntax_for(language: &str) -> Option<&'static syntect::parsing::SyntaxReference> {
    let set = syntaxes();
    let alias = match language {
        "sh" | "bash" | "zsh" | "shell" | "fish" | "console" | "shellscript" => "bash",
        "js" | "javascript" | "jsx" | "mjs" | "cjs" | "ts" | "typescript" | "tsx" | "node" => "js",
        "yml" | "yaml" => "yaml",
        "rs" | "rust" => "rs",
        "py" | "python" => "py",
        "cs" | "csharp" => "cs",
        "golang" => "go",
        "rb" | "ruby" => "rb",
        "md" | "markdown" => "md",
        "latex" => "tex",
        "batch" | "cmd" => "bat",
        "jsonc" | "json5" => "json",
        "vue" | "svelte" | "xhtml" => "html",
        "makefile" | "make" => "make",
        other => other,
    };
    // Prostý `php` v poznámce bývá bez `<?php`; „PHP Source“ začíná rovnou v kódu.
    if alias == "php" {
        return set.find_syntax_by_name("PHP Source");
    }
    set.find_syntax_by_token(alias)
        .filter(|syntax| syntax.name != "Plain Text")
}

fn syntax_line(
    parse: &ParseState,
    scopes: &ScopeStack,
    line: &str,
) -> (Vec<(Range<usize>, Token)>, ParseState, ScopeStack) {
    let mut parse = parse.clone();
    let mut scopes = scopes.clone();
    if line.len() > MAX_LINE {
        return (Vec::new(), parse, scopes);
    }
    // Balík je přeložený pro řádky s koncem řádku.
    let text = format!("{line}\n");
    let Ok(ops) = parse.parse_line(&text, syntaxes()) else {
        return (Vec::new(), parse, scopes);
    };
    let mut out: Vec<(Range<usize>, Token)> = Vec::new();
    let mut last = 0;
    let mut push = |range: Range<usize>, token: Option<Token>| {
        let Some(token) = token.filter(|_| range.start < range.end) else {
            return;
        };
        match out.last_mut() {
            Some((previous, kind)) if previous.end == range.start && *kind == token => {
                previous.end = range.end;
            }
            _ => out.push((range, token)),
        }
    };
    for (position, op) in &ops {
        let position = (*position).min(line.len());
        if position > last {
            push(last..position, token_of(&scopes));
            last = position;
        }
        // Neplatná operace by jen rozhodila obarvení zbytku řádku; parser ji sám nevydá.
        let _ = scopes.apply(op);
    }
    push(last..line.len(), token_of(&scopes));
    (out, parse, scopes)
}

/// Druh úseku podle nejhlubšího scope, který něco znamená (`punctuation…` se předá
/// okolnímu scope, takže uvozovky patří řetězci).
fn token_of(scopes: &ScopeStack) -> Option<Token> {
    let table = scope_table();
    scopes.as_slice().iter().rev().find_map(|scope| {
        table
            .iter()
            .find(|(prefix, _)| prefix.is_prefix_of(*scope))
            .map(|(_, token)| *token)
    })
}

/// Předpony scope v pořadí důležitosti: první shoda vyhrává.
const SCOPES: &[(&str, Token)] = &[
    ("comment", Token::Comment),
    ("string", Token::String),
    ("constant.numeric", Token::Number),
    ("constant", Token::Constant),
    ("keyword.operator", Token::Operator),
    ("keyword", Token::Keyword),
    ("storage.type.numeric", Token::Type),
    ("storage.type.core", Token::Type),
    ("storage.type.primitive", Token::Type),
    ("storage.type", Token::Keyword),
    ("storage", Token::Keyword),
    ("entity.name.function", Token::Function),
    ("entity.name.tag.yaml", Token::Property),
    ("entity.name.tag", Token::Keyword),
    ("entity.name", Token::Type),
    ("entity.other.attribute-name", Token::Property),
    ("entity.other.inherited-class", Token::Type),
    ("support.function", Token::Function),
    ("support.constant", Token::Constant),
    ("support.type", Token::Type),
    ("support.class", Token::Type),
    ("support.variable", Token::Variable),
    ("variable.function", Token::Function),
    ("variable.language", Token::Keyword),
    ("variable.other.member", Token::Property),
    ("variable.other.property", Token::Property),
    ("variable", Token::Variable),
];

fn scope_table() -> &'static [(Scope, Token)] {
    static TABLE: OnceLock<Vec<(Scope, Token)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        SCOPES
            .iter()
            .filter_map(|(name, token)| Scope::new(name).ok().map(|scope| (scope, *token)))
            .collect()
    })
}

#[cfg(test)]
mod tests;
