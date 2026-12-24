//! Pravidla čtení YAML, na která spoléhají poznámky uživatelů. Výměna nebo aktualizace parseru
//! je nesmí změnit.

#![allow(clippy::expect_used)]

use samar_yaml::{Yaml, YamlError, parse};

/// Krátký zápis hodnoty: `t"text"`, `i5`, `u18…`, `f1.0`, `!(…)` pro značku.
fn show(value: &Yaml) -> String {
    match value {
        Yaml::Null => "null".to_owned(),
        Yaml::Bool(b) => b.to_string(),
        Yaml::Int(_) => format!("i{}", value.scalar_text().unwrap_or_default()),
        Yaml::UInt(_) => format!("u{}", value.scalar_text().unwrap_or_default()),
        Yaml::Float(_) => format!("f{}", value.scalar_text().unwrap_or_default()),
        Yaml::Text(text) => format!("t{text:?}"),
        Yaml::List(items) => {
            let items: Vec<String> = items.iter().map(show).collect();
            format!("[{}]", items.join(", "))
        }
        Yaml::Map(entries) => {
            let entries: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}: {}", show(k), show(v)))
                .collect();
            format!("{{{}}}", entries.join(", "))
        }
        Yaml::Tagged(inner) => format!("!({})", show(inner)),
    }
}

fn read(source: &str) -> String {
    parse(source).map_or_else(|_| "CHYBA".to_owned(), |value| show(&value))
}

fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter(|(source, expected)| read(source) != *expected)
        .map(|(source, expected)| format!("{source:?}: {} místo {expected}", read(source)))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn booleans_and_nulls_follow_yaml_1_2() {
    check(&[
        (
            "[yes, no, on, off, y, n, Yes, NO]",
            r#"[t"yes", t"no", t"on", t"off", t"y", t"n", t"Yes", t"NO"]"#,
        ),
        (
            "[true, True, TRUE, tRue, 'true']",
            r#"[true, true, true, t"tRue", t"true"]"#,
        ),
        ("[false, False, FALSE]", "[false, false, false]"),
        (
            "[~, null, Null, NULL, nUll, '']",
            r#"[null, null, null, null, t"nUll", t""]"#,
        ),
    ]);
}

#[test]
fn integers() {
    check(&[
        ("[0, 5, -5, +5, -0]", "[i0, i5, i-5, i5, i0]"),
        (
            "[0755, 007, 09, 00, -007, 0123456789]",
            r#"[t"0755", t"007", t"09", t"00", t"-007", t"0123456789"]"#,
        ),
        (
            "[0o17, 0x1F, 0b11, -0x10, +0x10]",
            "[i15, i31, i3, i-16, i16]",
        ),
        ("[0XFF, 0O17, 0B1]", r#"[t"0XFF", t"0O17", t"0B1"]"#),
        ("[1_000, 0x1_0, 1_0.5]", r#"[t"1_000", t"0x1_0", t"1_0.5"]"#),
        (
            "[9223372036854775807, -9223372036854775808]",
            "[i9223372036854775807, i-9223372036854775808]",
        ),
        (
            "[9223372036854775808, 18446744073709551615]",
            "[u9223372036854775808, u18446744073709551615]",
        ),
        // Mimo rozsah 64 bitů je chyba celého dokumentu, ne tichá ztráta přesnosti.
        ("a: 18446744073709551616", "CHYBA"),
        ("a: -9223372036854775809", "CHYBA"),
    ]);
}

#[test]
fn floats() {
    check(&[
        (
            "[1.0, 1.10, .5, 5., -1.5, +.5]",
            "[f1.0, f1.1, f0.5, f5.0, f-1.5, f0.5]",
        ),
        (
            "[1e3, 1E5, 12e03, 1.5e10]",
            "[f1000.0, f100000.0, f12000.0, f15000000000.0]",
        ),
        ("[00.5, 01e2]", "[f0.5, f100.0]"),
        (
            "[.inf, +.inf, -.inf, .INF, .nan, .NaN]",
            "[f.inf, f.inf, f-.inf, f.inf, f.nan, f.nan]",
        ),
        (
            "[inf, nan, NaN, infinity, +.nan, -.nan]",
            r#"[t"inf", t"nan", t"NaN", t"infinity", t"+.nan", t"-.nan"]"#,
        ),
        // Přetečení není nekonečno, ale text (třeba zkrácený hash commitu).
        (
            "[5e98621, -1e999, 1e-999]",
            r#"[t"5e98621", t"-1e999", f0.0]"#,
        ),
        (
            "a: &x 5e98621\nb: *x\n5e98621: c",
            r#"{t"a": t"5e98621", t"b": t"5e98621", t"5e98621": t"c"}"#,
        ),
    ]);
}

#[test]
fn float_text_is_the_shortest_with_a_point_or_an_exponent() {
    for (number, text) in [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (0.1, "0.1"),
        (1e-4, "0.0001"),
        (1.26e-5, "0.0000126"),
        (-1e-5, "-0.00001"),
        (9.999e-6, "9.999e-6"),
        (1e15, "1000000000000000.0"),
        (1.5e16, "1.5e16"),
        (1e300, "1e300"),
        (123456.789, "123456.789"),
        // Přesně 859282296948552.25: zaokrouhlí se na sudou číslici.
        (859282296948552.2, "859282296948552.2"),
        (f64::NAN, ".nan"),
        (f64::NEG_INFINITY, "-.inf"),
    ] {
        assert_eq!(Yaml::Float(number).scalar_text().as_deref(), Some(text));
    }
}

#[test]
fn dates_times_and_versions_stay_text() {
    check(&[(
        "[2026-12-01, 12:30, 1.2.3, 2026-12-01T10:20:00Z]",
        r#"[t"2026-12-01", t"12:30", t"1.2.3", t"2026-12-01T10:20:00Z"]"#,
    )]);
}

#[test]
fn tags() {
    check(&[
        ("a: !foo 5", r#"{t"a": !(i5)}"#),
        ("a: !foo '5'", r#"{t"a": !(t"5")}"#),
        ("a: !foo", r#"{t"a": !(null)}"#),
        ("a: !foo [1, !b x]", r#"{t"a": !([i1, !(t"x")])}"#),
        ("a: !foo {b: 1}", r#"{t"a": !({t"b": i1})}"#),
        ("!foo a: 1", r#"{!(t"a"): i1}"#),
        ("a: !<!foo> 5", r#"{t"a": !(i5)}"#),
        ("a: &x !foo 5\nb: *x", r#"{t"a": !(i5), t"b": !(i5)}"#),
        ("a: !include x.md", r#"{t"a": !(t"x.md")}"#),
        ("a: !degrees 180", r#"{t"a": !(i180)}"#),
        ("a: !str 5", r#"{t"a": !(i5)}"#),
        (
            "[!!str 1, !!str true, !!str null, !!str '']",
            r#"[t"1", t"true", t"null", t""]"#,
        ),
        (
            "[!!int '5', !!int 0x10, !!float 5, !!bool 'true', !!null ~]",
            "[i5, i16, f5.0, true, null]",
        ),
        ("a: !!int x", "CHYBA"),
        ("a: !!bool yes", "CHYBA"),
        (
            "[!!seq [1], !!map {a: 1}, !!set {a}]",
            r#"[[i1], {t"a": i1}, {t"a": null}]"#,
        ),
        // Neznámá značka jmenného prostoru YAML: skalár je text, jak je zapsaný.
        (
            "[!!foo 1, !!foo 1.50, !!foo true, !!foo ~]",
            r#"[t"1", t"1.50", t"true", t"~"]"#,
        ),
        ("a: !!foo 1 # poznámka", r#"{t"a": t"1"}"#),
        ("a: !!binary aGk=", r#"{t"a": t"aGk="}"#),
        ("a: !", r#"{t"a": !(null)}"#),
        ("a: !\nb: 1", r#"{t"a": !(null), t"b": i1}"#),
        ("a: ! x", r#"{t"a": !(t"x")}"#),
    ]);
}

#[test]
fn keys() {
    check(&[
        ("b: 1\na: 2\nc: 3", r#"{t"b": i1, t"a": i2, t"c": i3}"#),
        (
            "2026: a\ntrue: b\n1.50: c\nnull: d\n0755: e\nyes: f",
            r#"{i2026: t"a", true: t"b", f1.5: t"c", null: t"d", t"0755": t"e", t"yes": t"f"}"#,
        ),
        (
            "a: &x {k: 1}\nb:\n  <<: *x\n  k: 5",
            r#"{t"a": {t"k": i1}, t"b": {t"<<": {t"k": i1}, t"k": i5}}"#,
        ),
        ("[a, b]: 1", r#"{[t"a", t"b"]: i1}"#),
        ("? a\n: 1", r#"{t"a": i1}"#),
        ("? a", r#"{t"a": null}"#),
        ("? \n: v", r#"{null: t"v"}"#),
        ("{a: 1, b, c: }", r#"{t"a": i1, t"b": null, t"c": null}"#),
        ("a: 1\n'1': 2\n1: 3", r#"{t"a": i1, t"1": i2, i1: i3}"#),
        // Opakovaný klíč.
        ("a: 1\nb: 2\na: 3", "CHYBA"),
        ("a: {x: 1, x: 2}", "CHYBA"),
        ("a: 1\n'a': 2", "CHYBA"),
        ("16: 1\n0x10: 2", "CHYBA"),
        // Prázdný klíč v bloku.
        (": v", "CHYBA"),
        ("a: 1\n: v", "CHYBA"),
        ("a:\n  : v", "CHYBA"),
        ("- : v", "CHYBA"),
        ("- a\n-\n  b: 1\n  : v", "CHYBA"),
    ]);
}

#[test]
fn documents_and_layout() {
    check(&[
        ("", "null"),
        ("\n\n", "null"),
        ("# jen komentář\n", "null"),
        ("---\na: 1", r#"{t"a": i1}"#),
        ("a: 1\n...\n", r#"{t"a": i1}"#),
        ("a: 1\n---\nb: 2", "CHYBA"),
        ("a: 1\n---\n", "CHYBA"),
        // Samotný konec dokumentu (dřívější parser hlásil chybu).
        ("...\n", "null"),
        ("text", r#"t"text""#),
        ("- a\n- b", r#"[t"a", t"b"]"#),
        ("a: x\r\nb:\r\n  - y\r\n", r#"{t"a": t"x", t"b": [t"y"]}"#),
        ("\u{feff}a: 1", r#"{t"a": i1}"#),
        ("a:\ttab", r#"{t"a": t"tab"}"#),
        ("\ta: 1", "CHYBA"),
        ("a: 1\n\tb: 2", "CHYBA"),
        ("a:\n\tb: 2", "CHYBA"),
        ("a: 1\n b: 2", "CHYBA"),
        ("a: b: c", "CHYBA"),
        ("a: @x", "CHYBA"),
        ("a: `x`", "CHYBA"),
        ("a: %x", "CHYBA"),
        ("a: [", "CHYBA"),
        ("a: 'x", "CHYBA"),
        ("a: *x", "CHYBA"),
    ]);
}

#[test]
fn templates_and_obsidian_notations() {
    check(&[
        (
            "rok: {{field:rok}}",
            r#"{t"rok": {{t"field:rok": null}: null}}"#,
        ),
        ("a: {{date}} {{time}}", "CHYBA"),
        ("a: [[Poznámka]]", r#"{t"a": [[t"Poznámka"]]}"#),
        ("tags: #a", r#"{t"tags": null}"#),
        ("a: x #t\nb: x#t", r#"{t"a": t"x", t"b": t"x#t"}"#),
        // Tečka ve jménu kotvy je povolená (dřívější parser ji hlásil jako chybu).
        ("a: &b.c", r#"{t"a": null}"#),
        ("a: &b.c x", r#"{t"a": t"x"}"#),
    ]);
}

#[test]
fn block_scalars_and_quotes() {
    check(&[
        (
            "a: |\n  x\n  y\nb: >-\n  c\n  d",
            r#"{t"a": t"x\ny\n", t"b": t"c d"}"#,
        ),
        ("a: |\nb: 1", r#"{t"a": t"", t"b": i1}"#),
        ("a: |+\n  x\n\n", r#"{t"a": t"x\n\n"}"#),
        ("a: | # poznámka\n  5", r#"{t"a": t"5"}"#),
        // Bez konce řádku na konci dokumentu ho nemá ani blokový text.
        ("- |\n  x\n  ž\n- >\n  x\n  ž", r#"[t"x\nž\n", t"x ž"]"#),
        ("- |+\n  \"x\"", r#"[t"\"x\""]"#),
        ("- |\n  x\n  ", r#"[t"x\n"]"#),
        ("- \"x\\n\"", r#"[t"x\n"]"#),
        ("a: \"x\\ny \\u017e\"", r#"{t"a": t"x\ny ž"}"#),
        ("a: 'it''s'", r#"{t"a": t"it's"}"#),
        ("a: \"x\ny\"", r#"{t"a": t"x y"}"#),
        ("a: x\n  y", r#"{t"a": t"x y"}"#),
        // Komentář musí oddělit mezera (dřívější parser text za `#` tiše zahodil).
        ("a: |#x", "CHYBA"),
    ]);
}

#[test]
fn nesting_is_limited_and_never_overflows_the_stack() {
    let lists = |depth: usize| "[".repeat(depth) + &"]".repeat(depth);
    let maps = |depth: usize| -> String {
        (0..depth)
            .map(|i| format!("{}a:\n", " ".repeat(i)))
            .collect()
    };
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            assert!(parse(&lists(64)).is_ok());
            assert!(parse(&maps(64)).is_ok());
            assert!(parse(&lists(65)).is_err());
            assert!(parse(&maps(66)).is_err());
            assert!(parse(&lists(100_000)).is_err());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn many_aliases_are_fine_but_bombs_are_not() {
    let many = "a: &x 1\nb: [".to_owned() + &"*x, ".repeat(500) + "]";
    assert!(parse(&many).is_ok());
    let mut bomb = "a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n".to_owned();
    for i in 1..12 {
        let alias = format!("*a{}, ", i - 1).repeat(10);
        bomb += &format!("a{i}: &a{i} [{alias}]\n");
    }
    assert!(parse(&bomb).is_err());
}

fn error(source: &str) -> YamlError {
    parse(source).expect_err(source)
}

#[test]
fn errors_have_a_line() {
    for (source, line) in [
        ("a: 1\nb: c: d", 2),
        ("a: 1\nb: @x", 2),
        ("a: 1\n b: 2", 2),
        ("a: 1\nb: 18446744073709551616", 2),
        ("a: 1\nb: !!int x", 2),
        ("vytvořeno: {{date}} {{time}}", 1),
        // Místo, kde neuzavřený zápis začíná (dřívější parser ukazoval na konec textu).
        ("a: 1\nb: [\n", 2),
        ("a: 1\nb: 'x\n", 2),
        ("a: 1\nb: 2\na: 3", 3),
        ("a: 1\n---\nb: 2", 3),
        ("a: 1\n: v", 2),
        ("\ta: 1", 1),
    ] {
        assert_eq!(error(source).line, Some(line), "{source}");
    }
}

#[test]
fn values_are_reached_by_type() {
    let doc = parse("a: 5\nb: x\nc: -1\nd: !t {e: 1}\n5: y").unwrap();
    assert_eq!(doc.get("a").and_then(Yaml::as_u64), Some(5));
    assert_eq!(doc.get("a").and_then(Yaml::as_i64), Some(5));
    assert_eq!(doc.get("a").and_then(Yaml::as_str), None);
    assert_eq!(doc.get("b").and_then(Yaml::as_str), Some("x"));
    assert_eq!(doc.get("b").and_then(Yaml::as_u64), None);
    assert_eq!(doc.get("c").and_then(Yaml::as_i64), Some(-1));
    assert_eq!(doc.get("c").and_then(Yaml::as_u64), None);
    let inner = doc.get("d").and_then(|d| d.get("e"));
    assert_eq!(inner, Some(&Yaml::Int(1)));
    assert_eq!(doc.get("5"), None);
    assert_eq!(doc.get("b").and_then(|b| b.get("x")), None);
    assert_eq!(doc.as_map().map(<[_]>::len), Some(5));
    assert_eq!(doc.get("d").and_then(Yaml::scalar_text), None);
    assert_eq!(Yaml::UInt(u64::MAX).as_u64(), Some(u64::MAX));
    assert_eq!(Yaml::UInt(u64::MAX).as_i64(), None);
}

#[test]
fn error_texts_are_for_users() {
    for (source, text) in [
        ("a: 1\na: 2", "klíč „a“ se opakuje (řádek 2, sloupec 1)"),
        (
            "a: 18446744073709551616",
            "celé číslo 18446744073709551616 se nevejde do 64 bitů (řádek 1, sloupec 4)",
        ),
        (
            "a: !!int x",
            "hodnota neodpovídá své značce `!!` (řádek 1, sloupec 10)",
        ),
        (
            "a: *x",
            "odkaz `*` vede na neznámou kotvu `&` (řádek 1, sloupec 4)",
        ),
        (": v", "před dvojtečkou chybí klíč (řádek 1, sloupec 1)"),
        ("a: [", "unclosed bracket '[' (řádek 1, sloupec 4)"),
        (
            "a: b: c",
            "mapping values are not allowed in this context (řádek 1, sloupec 5)",
        ),
    ] {
        assert_eq!(error(source).to_string(), text, "{source}");
    }
    assert_eq!(
        error(&("[".repeat(99) + &"]".repeat(99))).message,
        "příliš hluboké vnoření"
    );
    assert!(
        error("a: 1\n---\nb: 2")
            .message
            .starts_with("víc dokumentů")
    );
}
