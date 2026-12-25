//! Načítání definic `.sublime-syntax` v kopii syntectu (`vendor/syntect`, #324).
//!
//! Očekávané hodnoty jsou zachycené s `yaml-rust2`, než ho nahradil vlastní strom nad
//! `granit-parser`. Samar vlastní definice nenačítá, kopie je ale má číst stejně jako
//! původní syntect.

#![allow(clippy::unwrap_used)]

use std::fmt::Write;
use syntect::parsing::syntax_definition::{Context, ContextReference, MatchOperation, Pattern};
use syntect::parsing::{ParseState, ParseSyntaxError, Scope, SyntaxDefinition, SyntaxSetBuilder};

/// Vlastní malá gramatika se vším, na čem u skalárů, kotev a zápisu kolekcí záleží.
const GRAMMAR: &str = r##"%YAML 1.2
---
# Komentář před prvním klíčem
name: Ukázka
file_extensions: [uka, "ukz", 7, '8', null]
hidden_file_extensions:
- .ukarc
first_line_match: ^#!.*\buka\b
scope: source.uka
hidden: TRUE
variables:
  ident: '[[:alpha:]_]\w*'
  call: "{{ident}}(?=\\()"
  cislo: 42
contexts:
  prototype:
    - include: comments
  main:
    - match: \b(if)\s+(not)\s+(\w+)\s+(\w+)\s+(\w+)\s+(\w+)
      captures:
        1: keyword.one.uka
        0x2: keyword.two.uka
        0o3: keyword.three.uka
        +4: keyword.four.uka
        '5': ignored.string.uka
        6.0: ignored.real.uka
        9: ignored.missing.uka
    - match: '{{call}}'
      scope: entity.name.function.uka
    - &number
      match: \b\d+\b
      scope: constant.numeric.uka
    - match: '"'
      scope: punctuation.begin.uka
      push: &string
        - meta_scope: string.quoted.uka
        - meta_include_prototype: false
        - match: \\.
          scope: constant.character.escape.uka
        - match: '"'
          scope: punctuation.end.uka
          pop: true
    - match: <<(\w+)
      push: [heredoc, header]
    - match: \[
      push:
        - - clear_scopes: 1
          - meta_content_scope: meta.list.uka
          - *number
          - {match: '\]', pop: 1}
    - match: |-
        (?x)
          @
          (\w+)   # jméno
    - match: >-
        first
        second
      scope: invalid.folded.uka
    - match: \bembed\b
      embed: scope:source.other#inner
      embed_scope: meta.embedded.uka
      escape: \bend\b
      escape_captures: {0: keyword.end.uka}
    - match: '`'
      push: *string
      with_prototype:
        - match: $
          pop: yes
  heredoc:
    - clear_scopes: true
    - match: ^\1$
      pop:
  header:
    - meta_include_prototype: False
    - match: $
      set: Jiná Syntaxe.sublime-syntax#part
  comments:
    - match: "#.*\u0024"
      scope: comment.line.uka
...
"##;

fn scopes(scopes: &[Scope]) -> String {
    let names: Vec<_> = scopes.iter().map(|scope| scope.build_string()).collect();
    names.join(" ")
}

fn dump_context(name: &str, context: &Context, out: &mut String) {
    writeln!(
        out,
        "{name}: scope=[{}] content=[{}] prototype={} clear={:?} backrefs={}",
        scopes(&context.meta_scope),
        scopes(&context.meta_content_scope),
        context.meta_include_prototype,
        context.clear_scopes,
        context.uses_backrefs,
    )
    .unwrap();
    for pattern in &context.patterns {
        match pattern {
            Pattern::Include(target) => writeln!(out, "  include {}", reference(target)).unwrap(),
            Pattern::Match(pattern) => {
                write!(out, "  {:?}", pattern.regex.regex_str()).unwrap();
                if !pattern.scope.is_empty() {
                    write!(out, " scope=[{}]", scopes(&pattern.scope)).unwrap();
                }
                for (index, names) in pattern.captures.iter().flatten() {
                    write!(out, " {index}=[{}]", scopes(names)).unwrap();
                }
                let targets = |refs: &[ContextReference]| {
                    let refs: Vec<_> = refs.iter().map(reference).collect();
                    refs.join(", ")
                };
                match &pattern.operation {
                    MatchOperation::Push(refs) => write!(out, " push({})", targets(refs)).unwrap(),
                    MatchOperation::Set(refs) => write!(out, " set({})", targets(refs)).unwrap(),
                    MatchOperation::Pop => write!(out, " pop").unwrap(),
                    MatchOperation::None => {}
                }
                if let Some(target) = &pattern.with_prototype {
                    write!(out, " with({})", reference(target)).unwrap();
                }
                out.push('\n');
            }
        }
    }
}

fn reference(reference: &ContextReference) -> String {
    match reference {
        ContextReference::Named { 0: name, .. } => name.clone(),
        ContextReference::Inline { 0: name, .. } => format!("<{name}>"),
        ContextReference::ByScope {
            scope,
            sub_context,
            with_escape,
            ..
        } => format!("scope {scope} {sub_context:?} escape={with_escape}"),
        ContextReference::File {
            name,
            sub_context,
            with_escape,
            ..
        } => format!("file {name:?} {sub_context:?} escape={with_escape}"),
        other => format!("{other:?}"),
    }
}

/// Čitelný výpis celé definice, kontexty podle abecedy.
fn dump(definition: &SyntaxDefinition) -> String {
    let mut out = String::new();
    writeln!(
        out,
        "{} [{}] {:?} first={:?} hidden={}",
        definition.name,
        definition.scope,
        definition.file_extensions,
        definition.first_line_match,
        definition.hidden,
    )
    .unwrap();
    let mut variables: Vec<_> = definition.variables.iter().collect();
    variables.sort();
    writeln!(out, "{variables:?}").unwrap();
    let mut contexts: Vec<_> = definition.contexts.iter().collect();
    contexts.sort_by_key(|(name, _)| *name);
    for (name, context) in contexts {
        dump_context(name, context, &mut out);
    }
    out
}

#[test]
fn definition_loads_exactly_as_before() {
    let definition = SyntaxDefinition::load_from_str(GRAMMAR, true, None).unwrap();
    assert_eq!(dump(&definition), EXPECTED);
}

const EXPECTED: &str = r##"Ukázka [source.uka] ["uka", "ukz", "8", ".ukarc"] first=Some("^#!.*\\buka\\b") hidden=true
[("call", "{{ident}}(?=\\()"), ("ident", "[[:alpha:]_]\\w*")]
#anon_main_0: scope=[string.quoted.uka] content=[] prototype=false clear=None backrefs=false
  "\\\\." scope=[constant.character.escape.uka]
  "\"" scope=[punctuation.end.uka] pop
#anon_main_1: scope=[] content=[meta.list.uka] prototype=true clear=Some(TopN(1)) backrefs=false
  "\\b\\d+\\b" scope=[constant.numeric.uka]
  "\\]" pop
#anon_main_2: scope=[] content=[meta.embedded.uka] prototype=false clear=None backrefs=false
  "\\bend\\b" 0=[keyword.end.uka] pop
#anon_main_3: scope=[] content=[] prototype=false clear=None backrefs=false
  "(?=\\bend\\b)" pop
#anon_main_4: scope=[string.quoted.uka] content=[] prototype=false clear=None backrefs=false
  "\\\\." scope=[constant.character.escape.uka]
  "\"" scope=[punctuation.end.uka] pop
#anon_main_5: scope=[] content=[] prototype=false clear=None backrefs=false
  "(?m:$)" pop
__main: scope=[] content=[] prototype=true clear=None backrefs=false
  include main
__start: scope=[] content=[source.uka] prototype=false clear=None backrefs=false
  "" push(__main)
comments: scope=[] content=[] prototype=true clear=None backrefs=false
  "#.*(?m:$)" scope=[comment.line.uka]
header: scope=[] content=[] prototype=false clear=None backrefs=false
  "(?m:$)" set(file "Jiná Syntaxe" Some("part") escape=false)
heredoc: scope=[] content=[] prototype=true clear=Some(All) backrefs=true
  "^\\1(?m:$)" pop
main: scope=[] content=[source.uka] prototype=true clear=None backrefs=false
  "\\b(if)\\s+(not)\\s+(\\w+)\\s+(\\w+)\\s+(\\w+)\\s+(\\w+)" 1=[keyword.one.uka] 2=[keyword.two.uka] 3=[keyword.three.uka] 4=[keyword.four.uka]
  "[\\p{L}_]\\w*(?=\\()" scope=[entity.name.function.uka]
  "\\b\\d+\\b" scope=[constant.numeric.uka]
  "\"" scope=[punctuation.begin.uka] push(<#anon_main_0>)
  "<<(\\w+)" push(heredoc, header)
  "\\[" push(<#anon_main_1>)
  "(?x)\n  @\n  (\\w+)   # jméno"
  "first second" scope=[invalid.folded.uka]
  "\\bembed\\b" push(<#anon_main_2>, scope source.other Some("inner") escape=true) with(<#anon_main_3>)
  "`" push(<#anon_main_4>) with(<#anon_main_5>)
prototype: scope=[] content=[] prototype=false clear=None backrefs=false
  include comments
"##;

/// Stejná gramatika v analyzátoru: kotvy, booly i čísla skupin se projeví ve zvýraznění.
#[test]
fn loaded_definition_highlights_exactly_as_before() {
    let grammar = GRAMMAR
        .replace("embed: scope:source.other#inner", "embed: comments")
        .replace("set: Jiná Syntaxe.sublime-syntax#part", "pop: true");
    let definition = SyntaxDefinition::load_from_str(&grammar, true, None).unwrap();
    let mut builder = SyntaxSetBuilder::new();
    builder.add(definition);
    let set = builder.build();
    let mut state = ParseState::new(set.find_syntax_by_extension("uka").unwrap());
    let mut out = String::new();
    for line in [
        "if not a b c d # pozn\n",
        "foo(1) [2 x] \"a\\n#\" @x\n",
        "<<EOT 3\n",
        "4\n",
        "EOT\n",
        "embed # 5 end first second `q\n",
    ] {
        for (position, op) in state.parse_line(line, &set).unwrap() {
            writeln!(out, "{position} {op:?}").unwrap();
        }
        out.push_str("--\n");
    }
    assert_eq!(out, HIGHLIGHTED);
}

const HIGHLIGHTED: &str = r##"0 Push(<source.uka>)
0 Push(<keyword.one.uka>)
2 Pop(1)
3 Push(<keyword.two.uka>)
6 Pop(1)
7 Push(<keyword.three.uka>)
8 Pop(1)
9 Push(<keyword.four.uka>)
10 Pop(1)
15 Push(<comment.line.uka>)
21 Pop(1)
--
0 Push(<entity.name.function.uka>)
3 Pop(1)
4 Push(<constant.numeric.uka>)
5 Pop(1)
7 Clear(TopN(1))
8 Push(<meta.list.uka>)
8 Push(<constant.numeric.uka>)
9 Pop(1)
11 Pop(1)
12 Restore
13 Push(<string.quoted.uka>)
13 Push(<punctuation.begin.uka>)
14 Pop(1)
15 Push(<constant.character.escape.uka>)
17 Pop(1)
18 Push(<punctuation.end.uka>)
19 Pop(1)
19 Pop(1)
--
0 Clear(All)
--
--
3 Restore
--
5 Push(<meta.embedded.uka>)
6 Push(<comment.line.uka>)
29 Pop(1)
--
"##;

/// Chyba nese zprávu i pozici, obojí proto musí zůstat dostupné.
#[test]
fn yaml_errors_keep_their_position() {
    let error = |text: &str| match SyntaxDefinition::load_from_str(text, true, None) {
        Err(ParseSyntaxError::InvalidYaml(error)) => {
            let mark = error.marker();
            (mark.index(), mark.line(), mark.col(), error.to_string())
        }
        other => panic!("{text:?}: {other:?}"),
    };

    let (index, line, col, message) = error("název: a\nscope: b\nscope: c\n");
    assert_eq!((index, line, col), (25, 3, 7));
    assert!(
        message.contains("String(\"scope\"): duplicated key in mapping"),
        "{message}"
    );

    let (index, line, col, _) = error("name: a\nscope: @b\n");
    assert_eq!((index, line, col), (15, 2, 7));
}

#[test]
fn documents_without_a_definition_are_rejected() {
    let load = |text| SyntaxDefinition::load_from_str(text, true, None);
    assert!(matches!(load(""), Err(ParseSyntaxError::EmptyFile)));
    assert!(matches!(
        load("# jen komentář\n"),
        Err(ParseSyntaxError::EmptyFile)
    ));
    assert!(matches!(load("- a\n"), Err(ParseSyntaxError::TypeMismatch)));
    assert!(matches!(
        load("name: a\n"),
        Err(ParseSyntaxError::MissingMandatoryKey("contexts"))
    ));
}
