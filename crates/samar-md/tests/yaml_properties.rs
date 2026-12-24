//! Co uživatel uvidí ve vlastnostech pro záludné zápisy YAML. Tabulky popisují chování, na které
//! spoléhají poznámky lidí; výměna parseru je nesmí změnit.

use samar_md::{PropertyValue, frontmatter_of, property_entries, set_property};

/// Vlastnosti jako `klíč=typ:text`, u seznamu `klíč=list:[a|b]`; `CHYBA` při chybě YAML.
fn entries(yaml: &str) -> String {
    let note = format!("---\n{yaml}\n---\ntext\n");
    let Some(entries) = property_entries(&note) else {
        return "CHYBA".to_owned();
    };
    entries
        .iter()
        .map(|entry| {
            let kind = entry.value.kind().as_str();
            match &entry.value {
                PropertyValue::List(items) => format!("{}={kind}:[{}]", entry.key, items.join("|")),
                value => format!("{}={kind}:{}", entry.key, value.as_text()),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Vlastnosti pro index jako `klíč=[a|b]`; `CHYBA` při chybě YAML.
fn indexed(yaml: &str) -> String {
    let note = format!("---\n{yaml}\n---\ntext\n");
    match frontmatter_of(&note) {
        Some(front) if front.error.is_none() => front
            .properties
            .iter()
            .map(|p| format!("{}=[{}]", p.key, p.values.join("|")))
            .collect::<Vec<_>>()
            .join("; "),
        Some(_) => "CHYBA".to_owned(),
        None => "BEZ FRONTMATTERU".to_owned(),
    }
}

fn check(cases: &[(&str, &str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(yaml, typed, plain)| {
            let got = (entries(yaml), indexed(yaml));
            (got.0 != *typed || got.1 != *plain)
                .then(|| format!("{yaml:?}\n    {:?}\n    {:?}", got.0, got.1))
        })
        .collect();
    assert!(wrong.is_empty(), "jinak než čekáno:\n{}", wrong.join("\n"));
}

#[test]
fn words_that_look_like_booleans_stay_text() {
    check(&[
        ("a: yes", "a=text:yes", "a=[yes]"),
        ("a: no", "a=text:no", "a=[no]"),
        ("a: on", "a=text:on", "a=[on]"),
        ("a: Off", "a=text:Off", "a=[Off]"),
        ("a: y", "a=text:y", "a=[y]"),
        ("a: n", "a=text:n", "a=[n]"),
        ("y: 1", "y=number:1", "y=[1]"),
        ("on: 1", "on=number:1", "on=[1]"),
        ("a: true", "a=checkbox:true", "a=[true]"),
        ("a: False", "a=checkbox:false", "a=[false]"),
        ("a: tRue", "a=text:tRue", "a=[tRue]"),
        ("a: 'true'", "a=text:true", "a=[true]"),
        (
            "a: [yes, true, 'no']",
            "a=list:[yes|true|no]",
            "a=[yes|true|no]",
        ),
    ]);
}

#[test]
fn numbers_keep_their_spelling_rules() {
    check(&[
        ("a: 0755", "a=text:0755", "a=[0755]"),
        ("a: 007", "a=text:007", "a=[007]"),
        ("a: 09", "a=text:09", "a=[09]"),
        ("a: 0123456789", "a=text:0123456789", "a=[0123456789]"),
        ("a: 0", "a=number:0", "a=[0]"),
        ("a: -5", "a=number:-5", "a=[-5]"),
        ("a: +5", "a=number:5", "a=[5]"),
        ("a: 0o17", "a=number:15", "a=[15]"),
        ("a: 0x1F", "a=number:31", "a=[31]"),
        ("a: 0XFF", "a=text:0XFF", "a=[0XFF]"),
        ("a: 1_000", "a=text:1_000", "a=[1_000]"),
        ("a: 1.0", "a=number:1.0", "a=[1.0]"),
        ("a: 1.50", "a=number:1.5", "a=[1.5]"),
        ("a: .5", "a=number:0.5", "a=[0.5]"),
        ("a: 1e3", "a=number:1000.0", "a=[1000.0]"),
        ("a: 1.26e-5", "a=number:0.0000126", "a=[0.0000126]"),
        ("a: 1.26e-6", "a=number:1.26e-6", "a=[1.26e-6]"),
        (
            "a: 1e15",
            "a=number:1000000000000000.0",
            "a=[1000000000000000.0]",
        ),
        ("a: 1e16", "a=number:1e16", "a=[1e16]"),
        ("a: .inf", "a=number:.inf", "a=[.inf]"),
        ("a: -.INF", "a=number:-.inf", "a=[-.inf]"),
        ("a: .nan", "a=number:.nan", "a=[.nan]"),
        (
            "a: 18446744073709551615",
            "a=number:18446744073709551615",
            "a=[18446744073709551615]",
        ),
        ("a: 18446744073709551616", "CHYBA", "CHYBA"),
        // Zkrácený hash commitu není nekonečno.
        ("a: 5e98621", "a=text:5e98621", "a=[5e98621]"),
        ("a: inf", "a=text:inf", "a=[inf]"),
        ("a: 1.2.3", "a=text:1.2.3", "a=[1.2.3]"),
        ("a: 12:30", "a=text:12:30", "a=[12:30]"),
        ("a: 2026-12-01", "a=date:2026-12-01", "a=[2026-12-01]"),
        (
            "a: 2026-12-01 10:20",
            "a=text:2026-12-01 10:20",
            "a=[2026-12-01 10:20]",
        ),
    ]);
}

#[test]
fn tags_are_dropped_and_the_value_shows_as_text() {
    check(&[
        ("a: !foo 5", "a=text:5", "a=[5]"),
        ("a: !foo bar", "a=text:bar", "a=[bar]"),
        ("a: !foo true", "a=text:true", "a=[true]"),
        ("a: !foo [x, y]", "a=text:", "a=[]"),
        ("a: [!foo x, y]", "a=list:[x|y]", "a=[x|y]"),
        ("!foo a: 1", "a=number:1", "a=[1]"),
        ("a: !!str 1", "a=text:1", "a=[1]"),
        ("a: !!int '5'", "a=number:5", "a=[5]"),
        ("a: !!int x", "CHYBA", "CHYBA"),
        ("a: !!foo 1", "a=text:1", "a=[1]"),
        ("a: !", "a=text:", "a=[]"),
        ("a: ! 5", "a=text:5", "a=[5]"),
    ]);
}

#[test]
fn keys_keep_order_and_text() {
    check(&[
        (
            "b: 1\na: 2\nc: 3",
            "b=number:1; a=number:2; c=number:3",
            "b=[1]; a=[2]; c=[3]",
        ),
        (
            "2026: x\ntrue: y\n1.50: z",
            "2026=text:x; true=text:y; 1.5=text:z",
            "2026=[x]; true=[y]; 1.5=[z]",
        ),
        ("null: x\n~a: y", "~a=text:y", "~a=[y]"),
        ("0755: x", "0755=text:x", "0755=[x]"),
        ("\"x: y\": 1", "x: y=number:1", "x: y=[1]"),
        ("[a]: 1\nb: 2", "b=number:2", "b=[2]"),
        (
            "d: &x {k: 1}\ne:\n  <<: *x",
            "d=text:; e=text:",
            "d=[]; e=[]",
        ),
        ("<<: 5", "<<=number:5", "<<=[5]"),
        ("a: &b 5\nc: *b", "a=number:5; c=number:5", "a=[5]; c=[5]"),
        ("a: 1\nb: 2\na: 3", "CHYBA", "CHYBA"),
        ("1: x\n0x1: y", "CHYBA", "CHYBA"),
    ]);
}

#[test]
fn obsidian_notations_read_the_same() {
    check(&[
        ("", "", ""),
        ("# jen komentář", "", ""),
        ("a: [[Poznámka]]", "a=list:[]", "a=[]"),
        (
            "a: \"[[Poznámka]]\"",
            "a=text:[[Poznámka]]",
            "a=[[[Poznámka]]]",
        ),
        ("tags: #a", "tags=text:", "tags=[]"),
        ("a: x #t", "a=text:x", "a=[x]"),
        ("a: x#t", "a=text:x#t", "a=[x#t]"),
        ("a:", "a=text:", "a=[]"),
        ("a: ''", "a=text:", "a=[]"),
        ("a: ~", "a=text:", "a=[]"),
        ("a:\n- x\n- y", "a=list:[x|y]", "a=[x|y]"),
        ("a: [x,\n  y,]", "a=list:[x|y]", "a=[x|y]"),
        (
            "a: |\n  řádek\n  druhý\nb: 1",
            "a=text:řádek\ndruhý\n; b=number:1",
            "a=[řádek\ndruhý\n]; b=[1]",
        ),
        (
            "a: >-\n  slož\n  ený\nb: 1",
            "a=text:slož ený; b=number:1",
            "a=[slož ený]; b=[1]",
        ),
        (
            "a: x\r\nb:\r\n  - y\r",
            "a=text:x; b=list:[y]",
            "a=[x]; b=[y]",
        ),
        ("a:\tx", "a=text:x", "a=[x]"),
        ("rok: {{field:rok}}", "rok=text:", "rok=[]"),
        ("a: {{date}} {{time}}", "CHYBA", "CHYBA"),
        ("a: b: c", "CHYBA", "CHYBA"),
        ("a: [", "CHYBA", "CHYBA"),
        ("a: @x", "CHYBA", "CHYBA"),
        ("\ta: 1", "CHYBA", "CHYBA"),
        (": v", "CHYBA", "CHYBA"),
        ("a: 1\n: v", "CHYBA", "CHYBA"),
        ("jen text", "CHYBA", "CHYBA"),
        ("- x", "CHYBA", "CHYBA"),
        ("!foo {a: 1}", "CHYBA", "CHYBA"),
    ]);
}

#[test]
fn bom_before_the_frontmatter_is_ignored() {
    let note = "\u{feff}---\na: 1\n---\n";
    let entries = property_entries(note).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].key, "a");
    assert_eq!(frontmatter_of(note).unwrap().properties[0].key, "a");
}

/// Co editor vlastností zapíše, přečte zpátky se stejným typem.
#[test]
fn written_values_read_back_with_the_same_type() {
    let texts = [
        "ahoj",
        "yes",
        "No",
        "on",
        "true",
        "null",
        "~",
        "5",
        "0755",
        "007",
        "1_000",
        "0x1F",
        "0o17",
        "0b11",
        "-0x10",
        "0XFF",
        "+5",
        "1e3",
        "5e98621",
        ".inf",
        ".nan",
        "-.inf",
        "a: b",
        "a #b",
        "#a",
        "a:",
        ": a",
        "- a",
        "-",
        "[[Odkaz]]",
        "{a}",
        "!foo",
        "&a",
        "*a",
        "|",
        ">",
        "%x",
        "@x",
        "`x`",
        "'x'",
        "\"x\"",
        "a\\b",
        "a\nb",
        " mezery ",
        "<<",
        "=",
        "a, b",
        "---",
        "...",
        "?",
        "? a",
        "žluťoučký 🐎",
        "2026-13-01",
        "12:30",
    ];
    let numbers = ["0", "5", "-5", "3.5", "1.0", "18446744073709551615"];
    let mut values: Vec<PropertyValue> = texts
        .iter()
        .map(|t| PropertyValue::Text((*t).to_owned()))
        .collect();
    values.push(PropertyValue::Text(String::new()));
    values.extend(
        numbers
            .iter()
            .map(|n| PropertyValue::Number((*n).to_owned())),
    );
    values.push(PropertyValue::Date("2026-12-01".to_owned()));
    values.push(PropertyValue::Checkbox(true));
    values.push(PropertyValue::Checkbox(false));
    values.push(PropertyValue::List(Vec::new()));
    values.push(PropertyValue::List(
        texts.iter().map(|t| (*t).to_owned()).collect(),
    ));
    let mut wrong = Vec::new();
    for value in values {
        let note = "---\nprvní: 1\nposlední: x\n---\ntext\n";
        let edit = set_property(note, "první", &value);
        let mut out = note.to_owned();
        out.replace_range(edit.range, &edit.text);
        let back = property_entries(&out)
            .and_then(|entries| entries.into_iter().find(|e| e.key == "první"))
            .map(|entry| entry.value);
        if back.as_ref() != Some(&value) {
            wrong.push(format!("{value:?} -> {back:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
