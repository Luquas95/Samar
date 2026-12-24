use super::*;

/// Druhy úseků řádku jako `(text, druh)`.
fn tokens(code: &Code, line: &str) -> (Vec<(String, Token)>, Code) {
    let (tokens, next) = code.line(line);
    let spans = tokens
        .into_iter()
        .map(|(range, token)| (line[range].to_owned(), token))
        .collect();
    (spans, next)
}

fn first_line(info: &str, line: &str) -> Vec<(String, Token)> {
    let code = Code::for_info(info).expect("jazyk by měl být znám");
    tokens(&code, line).0
}

fn has(spans: &[(String, Token)], text: &str, token: Token) -> bool {
    spans.iter().any(|(t, k)| t == text && *k == token)
}

#[test]
fn language_is_the_first_word_of_the_info_string_in_lowercase() {
    assert_eq!(language("Rust"), Some("rust".into()));
    assert_eq!(language("rust title=\"main.rs\""), Some("rust".into()));
    assert_eq!(language("{.python}"), Some("python".into()));
    assert_eq!(language("js{1,3}"), Some("js".into()));
    assert_eq!(language("  "), None);
    assert_eq!(language(""), None);
}

#[test]
fn unknown_languages_are_not_highlighted() {
    assert!(Code::for_info("").is_none());
    assert!(Code::for_info("mermaid").is_none());
    assert!(Code::for_info("samar-js").is_none());
    assert!(Code::for_info("text").is_none());
}

#[test]
fn rust_keywords_strings_and_numbers() {
    let spans = first_line("rust", "fn main() { let x = \"ahoj\"; let y = 42; }");
    assert!(has(&spans, "fn", Token::Keyword), "{spans:?}");
    assert!(has(&spans, "main", Token::Function), "{spans:?}");
    assert!(has(&spans, "\"ahoj\"", Token::String), "{spans:?}");
    assert!(has(&spans, "42", Token::Number), "{spans:?}");
}

#[test]
fn every_language_of_the_issue_is_recognised() {
    for info in [
        "bash",
        "sh",
        "zsh",
        "yaml",
        "yml",
        "js",
        "javascript",
        "ts",
        "typescript",
        "html",
        "rust",
        "rs",
        "php",
        "ini",
        "env",
        "toml",
        "json",
        "python",
        "css",
        "sql",
    ] {
        assert!(Code::for_info(info).is_some(), "{info}");
    }
}

#[test]
fn bash_comments_strings_and_variables() {
    let spans = first_line("bash", "echo \"$HOME\" # domov");
    assert!(has(&spans, "# domov", Token::Comment), "{spans:?}");
    assert!(spans.iter().any(|(_, k)| *k == Token::String), "{spans:?}");
}

#[test]
fn yaml_keys_and_values() {
    let spans = first_line("yaml", "název: \"Samar\"");
    assert!(has(&spans, "název", Token::Property), "{spans:?}");
    assert!(has(&spans, "\"Samar\"", Token::String), "{spans:?}");
}

#[test]
fn javascript_keywords_and_comments() {
    let spans = first_line("js", "const a = 1; // poznámka");
    assert!(has(&spans, "const", Token::Keyword), "{spans:?}");
    assert!(has(&spans, "1", Token::Number), "{spans:?}");
    assert!(has(&spans, "// poznámka", Token::Comment), "{spans:?}");
}

#[test]
fn typescript_uses_the_javascript_grammar() {
    let spans = first_line("ts", "let a = 'x';");
    assert!(has(&spans, "'x'", Token::String), "{spans:?}");
}

#[test]
fn html_tags_and_attributes() {
    let spans = first_line("html", "<a href=\"x\">odkaz</a>");
    assert!(spans.iter().any(|(_, k)| *k == Token::Keyword), "{spans:?}");
    assert!(
        spans.iter().any(|(_, k)| *k == Token::Property),
        "{spans:?}"
    );
    assert!(has(&spans, "\"x\"", Token::String), "{spans:?}");
}

#[test]
fn php_without_opening_tag_is_highlighted() {
    let spans = first_line("php", "$a = strlen(\"x\");");
    assert!(
        spans.iter().any(|(_, k)| *k == Token::Variable),
        "{spans:?}"
    );
    assert!(has(&spans, "\"x\"", Token::String), "{spans:?}");
}

#[test]
fn state_carries_a_multiline_comment_to_the_next_line() {
    let code = Code::for_info("js").expect("js");
    let (first, code) = tokens(&code, "/* začátek");
    assert!(has(&first, "/* začátek", Token::Comment), "{first:?}");
    let (second, code) = tokens(&code, "konec */ let a = 1;");
    assert!(has(&second, "konec */", Token::Comment), "{second:?}");
    assert!(has(&second, "let", Token::Keyword), "{second:?}");
    let (third, _) = tokens(&code, "let b = 2;");
    assert!(!has(&third, "let b = 2;", Token::Comment), "{third:?}");
}

#[test]
fn equal_input_gives_equal_state() {
    let code = Code::for_info("rust").expect("rust");
    assert_eq!(code.line("let a = 1;").1, code.line("let a = 1;").1);
    assert_ne!(code.line("let a = r#\"").1, code.line("let a = 1;").1);
}

#[test]
fn very_long_lines_are_left_plain() {
    let code = Code::for_info("js").expect("js");
    let line = format!("let a = \"{}\";", "x".repeat(MAX_LINE));
    assert!(code.line(&line).0.is_empty());
}

#[test]
fn ini_sections_keys_values_and_comments() {
    assert!(has(&first_line("ini", "[server]"), "[server]", Token::Type));
    assert!(has(
        &first_line("ini", "; poznámka"),
        "; poznámka",
        Token::Comment
    ));
    let spans = first_line("ini", "port = 8080");
    assert!(has(&spans, "port", Token::Property), "{spans:?}");
    assert!(has(&spans, "=", Token::Operator), "{spans:?}");
    assert!(has(&spans, "8080", Token::Number), "{spans:?}");
    let spans = first_line("ini", "name = Samar notes ; konec");
    assert!(has(&spans, "Samar notes", Token::String), "{spans:?}");
    assert!(has(&spans, "; konec", Token::Comment), "{spans:?}");
}

#[test]
fn toml_values_have_types() {
    let spans = first_line("toml", "enabled = true");
    assert!(has(&spans, "enabled", Token::Property), "{spans:?}");
    assert!(has(&spans, "true", Token::Constant), "{spans:?}");
    let spans = first_line("toml", "tags = [\"a\", 'b', 3]");
    assert!(has(&spans, "\"a\"", Token::String), "{spans:?}");
    assert!(has(&spans, "'b'", Token::String), "{spans:?}");
    assert!(has(&spans, "3", Token::Number), "{spans:?}");
    assert!(has(
        &first_line("toml", "[[produkty]]"),
        "[[produkty]]",
        Token::Type
    ));
}

#[test]
fn env_files() {
    let spans = first_line(
        "env",
        "export DATABASE_URL=postgres://u:p@host/db # lokální",
    );
    assert!(has(&spans, "export", Token::Keyword), "{spans:?}");
    assert!(has(&spans, "DATABASE_URL", Token::Property), "{spans:?}");
    assert!(
        has(&spans, "postgres://u:p@host/db", Token::String),
        "{spans:?}"
    );
    assert!(has(&spans, "# lokální", Token::Comment), "{spans:?}");
    let spans = first_line("env", "PATH=\"$HOME/bin:$PATH\"");
    assert!(
        has(&spans, "\"$HOME/bin:$PATH\"", Token::String),
        "{spans:?}"
    );
    assert!(has(
        &first_line("env", "# jen komentář"),
        "# jen komentář",
        Token::Comment
    ));
    assert!(has(&first_line("env", "PORT=8080"), "8080", Token::Number));
}

#[test]
fn config_lines_have_no_state() {
    let code = Code::for_info("env").expect("env");
    assert_eq!(code.line("A=1").1, code);
}

/// Zvýrazní blok po řádcích a každý řádek porovná s úplným seznamem úseků.
fn assert_block(info: &str, lines: &[(&str, &[(&str, Token)])]) {
    let mut code = Code::for_info(info).expect("jazyk by měl být znám");
    for (line, expected) in lines {
        let (spans, next) = tokens(&code, line);
        let spans: Vec<_> = spans.iter().map(|(t, k)| (t.as_str(), *k)).collect();
        assert_eq!(spans, *expected, "{info}: {line:?}");
        code = next;
    }
}

/// Přesné hodnoty zachycené se syntectem 5.3.0 z crates.io (bincode, yaml-rust): kopie ve
/// `vendor/syntect` musí přibalené gramatiky načíst a zvýraznit stejně (#324).
#[test]
fn bundled_grammars_highlight_exactly_as_before() {
    use Token::{
        Comment, Constant, Function, Keyword, Number, Operator, Property, String, Variable,
    };
    assert_block(
        "rust",
        &[
            ("// součet", &[("// součet", Comment)]),
            (
                "pub fn add(a: u32) -> String {",
                &[
                    ("pub", Keyword),
                    ("fn", Keyword),
                    ("add", Function),
                    ("a", Variable),
                    ("u32", Keyword),
                ],
            ),
            (
                "    let text = \"x\\n\"; /* a",
                &[
                    ("let", Keyword),
                    ("=", Operator),
                    ("\"x", String),
                    ("\\n", Constant),
                    ("\"", String),
                    ("/* a", Comment),
                ],
            ),
            (
                "    b */ format!(\"{}\", a + 0x1F)",
                &[
                    ("    b */", Comment),
                    ("\"", String),
                    ("{}", Constant),
                    ("\"", String),
                    ("+", Operator),
                    ("0x1F", Number),
                ],
            ),
            ("}", &[]),
        ],
    );
    assert_block(
        "yaml",
        &[
            ("# nastavení", &[("# nastavení", Comment)]),
            (
                "name: \"Samar\"",
                &[("name", Property), ("\"Samar\"", String)],
            ),
            ("count: 42", &[("count", Property), ("42", Number)]),
            (
                "enabled: true",
                &[("enabled", Property), ("true", Constant)],
            ),
            ("items:", &[("items", Property)]),
            ("  - první", &[("první", String)]),
            ("text: |", &[("text", Property), ("|", Keyword)]),
            ("  key: 1", &[("  key: 1", String)]),
        ],
    );
}
