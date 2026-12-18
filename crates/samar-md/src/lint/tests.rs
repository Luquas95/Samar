use super::*;

fn run(text: &str) -> String {
    lint(text, &LintRules::default(), None).text
}

/// Jen jedno pravidlo (ostatní vypnutá).
fn only(text: &str, set: impl FnOnce(&mut LintRules)) -> String {
    let mut rules = LintRules::none();
    set(&mut rules);
    lint(text, &rules, None).text
}

#[test]
fn defaults_are_markdownlint_defaults() {
    let rules = LintRules::default();
    assert_eq!(rules.list_marker, ListStyle::Consistent);
    assert_eq!(rules.ul_indent, 2);
    assert_eq!(rules.max_blank_lines, 1);
    assert_eq!(rules.ordered_prefix, OrderedStyle::OneOrOrdered);
    assert_eq!(rules.emphasis_style, MarkStyle::Consistent);
    assert_eq!(rules.strong_style, MarkStyle::Consistent);
    assert!(rules.trailing_spaces && rules.hard_tabs && rules.final_newline);
    assert!(rules.heading_blank_lines && rules.list_blank_lines && rules.table_blank_lines);
    // Opravy, po kterých by Obsidian ukázal poznámku jinak (text → nadpis, tučné), jsou vypnuté.
    assert!(!rules.heading_missing_space && !rules.closed_heading_missing_space);
    assert!(!rules.emphasis_space);
    for text in ["##Nadpis\n", "##Nadpis##\n", "a ** tučně ** b\n"] {
        assert_eq!(run(text), text);
    }
    // Každé pravidlo má kód markdownlint v popisu a vlastní klíč.
    for rule in RULES {
        assert!(rule.description.starts_with(rule.code), "{rule:?}");
        assert!(rule.setting.starts_with("linter."), "{rule:?}");
        assert_eq!(RULES.iter().filter(|r| r.key() == rule.key()).count(), 1);
    }
}

#[test]
fn settings_keep_old_keys_and_fall_back_to_defaults() {
    let rules = LintRules::from_settings(|key| match key {
        "trailing-spaces" => Some(RuleValue::Bool(false)),
        "max-blank-lines" => Some(RuleValue::Int(0)),
        "heading-blank-lines" => Some(RuleValue::Bool(false)),
        "list-marker" => Some(RuleValue::Text("-".into())),
        "final-newline" => Some(RuleValue::Bool(false)),
        "ul-indent" => Some(RuleValue::Int(99)),
        "emphasis-style" => Some(RuleValue::Text("nesmysl".into())),
        "hard-tabs" => Some(RuleValue::Text("ano".into())),
        _ => None,
    });
    assert!(!rules.trailing_spaces && !rules.heading_blank_lines && !rules.final_newline);
    assert_eq!(rules.max_blank_lines, 0);
    assert_eq!(rules.list_marker, ListStyle::Dash);
    assert_eq!(rules.ul_indent, 8);
    assert_eq!(rules.emphasis_style, MarkStyle::Consistent);
    assert!(rules.hard_tabs);
    // Dřívější „Neměnit“ (prázdná hodnota) zůstává.
    let rules = LintRules::from_settings(|key| {
        (key == "list-marker").then(|| RuleValue::Text(String::new()))
    });
    assert_eq!(rules.list_marker, ListStyle::Off);
}

#[test]
fn md004_list_marker() {
    let consistent = |t: &str| only(t, |r| r.list_marker = ListStyle::Consistent);
    assert_eq!(consistent("* a\n+ b\n- c\n"), "* a\n* b\n* c\n");
    let dash = |t: &str| only(t, |r| r.list_marker = ListStyle::Dash);
    assert_eq!(
        dash("* a\n  + b\n- c\n\n* * *\n\n*kurzíva*\n"),
        "- a\n  - b\n- c\n\n* * *\n\n*kurzíva*\n"
    );
    let sublist = |t: &str| only(t, |r| r.list_marker = ListStyle::Sublist);
    assert_eq!(
        sublist("* a\n  * b\n    * c\n* d\n"),
        "* a\n  - b\n    * c\n* d\n"
    );
}

#[test]
fn md005_ordered_items_aligned() {
    let fix = |t: &str| only(t, |r| r.list_indent = true);
    assert_eq!(fix("1. a\n 2. b\n"), "1. a\n2. b\n");
    // Zarovnání doprava je v pořádku.
    assert_eq!(fix(" 9. a\n10. b\n"), " 9. a\n10. b\n");
}

#[test]
fn md007_unordered_indent() {
    let fix = |t: &str| only(t, |r| r.ul_indent = 2);
    assert_eq!(fix("* a\n   * b\n"), "* a\n  * b\n");
    assert_eq!(fix("- a\n    - b\n        - c\n"), "- a\n  - b\n    - c\n");
    // Pod číslovaným seznamem se odsazení nemění.
    assert_eq!(fix("1. a\n   - b\n"), "1. a\n   - b\n");
}

#[test]
fn md009_trailing_spaces() {
    let fix = |t: &str| only(t, |r| r.trailing_spaces = true);
    assert_eq!(fix("a   \nb\n"), "a  \nb\n");
    assert_eq!(fix("a  \nb\n"), "a  \nb\n");
    assert_eq!(fix("a \nb\n"), "a\nb\n");
    // Na konci odstavce a souboru zalomení nic neznamená.
    assert_eq!(fix("a   \n\nb   \n"), "a\n\nb\n");
    // Tabulátory na konci parser Samaru čte jako zalomení: zůstane jako dvě mezery.
    assert_eq!(fix("a\t\t\nb\n"), "a  \nb\n");
    assert_eq!(fix("a\t\t\n\nb\n"), "a\n\nb\n");
    assert_eq!(fix("  \n"), "\n");
}

#[test]
fn md010_hard_tabs() {
    let fix = |t: &str| only(t, |r| r.hard_tabs = true);
    assert_eq!(fix("- a\n\t- b\n"), "- a\n    - b\n");
    assert_eq!(fix("a\tb\n"), "a b\n");
    // Kód (blok i v řádku) zůstane.
    let code = "```\n\tkód\n```\n\n`a\tb`\n";
    assert_eq!(fix(code), code);
}

#[test]
fn md012_blank_lines() {
    let fix = |t: &str| only(t, |r| r.max_blank_lines = 1);
    assert_eq!(fix("a\n\n\n\nb\n"), "a\n\nb\n");
    let fix2 = |t: &str| only(t, |r| r.max_blank_lines = 2);
    assert_eq!(fix2("a\n\n\n\nb\n"), "a\n\n\nb\n");
    let code = "```\n\n\n\n```\n";
    assert_eq!(fix(code), code);
}

#[test]
fn md018_md020_missing_space_but_tags_stay() {
    let fix = |t: &str| {
        only(t, |r| {
            r.heading_missing_space = true;
            r.closed_heading_missing_space = true;
        })
    };
    assert_eq!(fix("##Nadpis\n"), "## Nadpis\n");
    assert_eq!(fix("###Nadpis###\n"), "### Nadpis ###\n");
    // `#tag` je tag Obsidianu, ne nadpis.
    assert_eq!(fix("#tag\n#tag #další\n"), "#tag\n#tag #další\n");
    assert_eq!(fix("#Nadpis\n"), "#Nadpis\n");
}

#[test]
fn md019_md021_multiple_spaces() {
    let fix = |t: &str| {
        only(t, |r| {
            r.heading_multiple_space = true;
            r.closed_heading_multiple_space = true;
        })
    };
    assert_eq!(fix("#  Nadpis\n"), "# Nadpis\n");
    assert_eq!(fix("##  Nadpis  ##\n"), "## Nadpis ##\n");
    assert_eq!(fix("# C#\n"), "# C#\n");
}

#[test]
fn md022_blank_lines_around_headings() {
    let fix = |t: &str| only(t, |r| r.heading_blank_lines = true);
    assert_eq!(
        fix("úvod\n# Nadpis\ntext\n#tag\n## Další\n"),
        "úvod\n\n# Nadpis\n\ntext\n#tag\n\n## Další\n"
    );
    assert_eq!(fix("# První\n\ntext\n"), "# První\n\ntext\n");
    // Hned za frontmatterem prázdný řádek být nemusí (markdownlint `include_front_matter`).
    assert_eq!(
        fix("---\na: 1\n---\n# Nadpis\n"),
        "---\na: 1\n---\n# Nadpis\n"
    );
    // Nadpis v citaci: prázdný řádek je `>`.
    assert_eq!(
        fix("> text\n> # N\n> dál\n"),
        "> text\n>\n> # N\n>\n> dál\n"
    );
}

#[test]
fn md023_heading_start_left() {
    let fix = |t: &str| only(t, |r| r.heading_start_left = true);
    assert_eq!(fix("text\n\n  # Nadpis\n"), "text\n\n# Nadpis\n");
}

#[test]
fn md027_blockquote_space() {
    let fix = |t: &str| only(t, |r| r.blockquote_space = true);
    assert_eq!(fix(">  text\n>  dál\n"), "> text\n> dál\n");
    assert_eq!(
        fix(">  [!note] Titul\n> obsah\n"),
        "> [!note] Titul\n> obsah\n"
    );
}

#[test]
fn md029_ordered_prefix() {
    let fix = |t: &str| only(t, |r| r.ordered_prefix = OrderedStyle::OneOrOrdered);
    assert_eq!(fix("1. a\n3. b\n7. c\n"), "1. a\n2. b\n3. c\n");
    assert_eq!(fix("1. a\n1. b\n1. c\n"), "1. a\n1. b\n1. c\n");
    assert_eq!(fix("0. a\n0. b\n"), "0. a\n1. b\n");
    // Seznam od 3 zůstane: změnilo by se zobrazené číslo.
    assert_eq!(fix("3. a\n5. b\n"), "3. a\n5. b\n");
    let one = |t: &str| only(t, |r| r.ordered_prefix = OrderedStyle::One);
    assert_eq!(one("1. a\n2. b\n"), "1. a\n1. b\n");
}

#[test]
fn md030_list_marker_space() {
    let fix = |t: &str| only(t, |r| r.list_marker_space = true);
    assert_eq!(fix("-   a\n-  b\n"), "- a\n- b\n");
    assert_eq!(fix("1.  a\n2.   b\n"), "1. a\n2. b\n");
    assert_eq!(
        fix("-  [ ] úkol 📅 2026-12-18\n"),
        "- [ ] úkol 📅 2026-12-18\n"
    );
}

#[test]
fn md031_md032_md058_blank_lines_around_blocks() {
    let fences = |t: &str| only(t, |r| r.fence_blank_lines = true);
    assert_eq!(
        fences("text\n```\nkód\n```\ndál\n"),
        "text\n\n```\nkód\n```\n\ndál\n"
    );
    let lists = |t: &str| only(t, |r| r.list_blank_lines = true);
    assert_eq!(lists("Úvod\n- a\n- b\n***\n"), "Úvod\n\n- a\n- b\n\n***\n");
    // Líné pokračování patří k položce.
    assert_eq!(lists("- a\npokračování\n"), "- a\npokračování\n");
    let tables = |t: &str| only(t, |r| r.table_blank_lines = true);
    assert_eq!(
        tables("Úvod\n\n| a | b |\n| - | - |\n| 1 | 2 |\n> citace\n"),
        "Úvod\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n> citace\n"
    );
    // Vzorce tabulky zůstanou hned pod ní.
    let formulas = "| a |\n| - |\n| 1 |\n<!-- TBLFM: @2$1=1 -->\n";
    assert_eq!(tables(formulas), formulas);
}

#[test]
fn md034_bare_urls() {
    let fix = |t: &str| only(t, |r| r.bare_urls = true);
    assert_eq!(
        fix("Viz https://example.com/a. Piš na user@user.abc.\n"),
        "Viz <https://example.com/a>. Piš na <user@user.abc>.\n"
    );
    let kept = "[odkaz](https://example.com) <https://example.com> `https://example.com`\n\
                [[https://example.com]] [https://example.com]\n";
    assert_eq!(fix(kept), kept);
}

#[test]
fn md037_md038_md039_spaces_inside() {
    let emphasis = |t: &str| only(t, |r| r.emphasis_space = true);
    assert_eq!(emphasis("a ** tučně ** b\n"), "a **tučně** b\n");
    assert_eq!(emphasis("a _ kurzíva _ b\n"), "a _kurzíva_ b\n");
    assert_eq!(emphasis("2 * 3 * 4\n"), "2 * 3 * 4\n");
    let code = |t: &str| only(t, |r| r.code_space = true);
    assert_eq!(code("`  kód  ` a `kód `\n"), "`kód` a `kód`\n");
    assert_eq!(code("` kód ` a `` `x` ``\n"), "` kód ` a `` `x` ``\n");
    let link = |t: &str| only(t, |r| r.link_space = true);
    assert_eq!(link("[ text ](https://x.cz)\n"), "[text](https://x.cz)\n");
    assert_eq!(link("[[ poznámka ]]\n"), "[[ poznámka ]]\n");
}

#[test]
fn md049_md050_emphasis_style() {
    let fix = |t: &str| {
        only(t, |r| {
            r.emphasis_style = MarkStyle::Consistent;
            r.strong_style = MarkStyle::Consistent;
        })
    };
    assert_eq!(fix("*a* _b_ __c__ **d**\n"), "*a* *b* __c__ __d__\n");
    let underscore = |t: &str| only(t, |r| r.emphasis_style = MarkStyle::Underscore);
    // Uvnitř slova jen hvězdička.
    assert_eq!(underscore("*a* slo*vo*\n"), "_a_ slo*vo*\n");
}

#[test]
fn md047_final_newline() {
    let fix = |t: &str| only(t, |r| r.final_newline = true);
    assert_eq!(fix("a"), "a\n");
    assert_eq!(fix("a\n\n\n"), "a\n");
    assert_eq!(fix(""), "");
    assert_eq!(only("a\n\n\n\nb", |_| {}), "a\n\n\n\nb");
}

#[test]
fn indented_code_is_left_alone() {
    let text = "Text\n\n    * kód   \n\n    další kód\t\n\nPo kódu  \n* položka\n    pokračování\n";
    assert_eq!(
        run(text),
        "Text\n\n    * kód   \n\n    další kód\t\n\nPo kódu\n\n* položka\n    pokračování\n"
    );
}

/// Syntaxe Obsidianu, frontmatter, kód, matematika, komentáře a HTML zůstanou beze změny.
#[test]
fn obsidian_syntax_and_verbatim_blocks_stay() {
    let text = "---\nklíč:   x   \ntags: [a]\n---\n# Nadpis\n\n#tag #další/tag\n\n\
        > [!note]  Titulek\n> obsah [[Poznámka|alias]]\n\n\
        | Odkaz | Embed |\n| --- | --- |\n| [[A\\|b]] | ![[obr.png|100]] |\n\n\
        - [ ] úkol ⏫ 📅 2026-12-18 [[Projekt]]\n- [x] hotovo ✅ 2026-12-01 ^blok1\n\n\
        Text s poznámkou[^1] a $a  *  b$ a %% komentář  *  x * %%.\n\n\
        %%\nvíce   \n\n\n\nřádků\t\n%%\n\n\
        $$\nx  =  1   \n\n$$\n\n\
        ```py\nx = 1   \n\n\n\n# komentář\n\tdal\n```\n\n\
        <div>\n  *  html   \n</div>\n\n\
        [^1]: Poznámka pod čarou.\n\n\
        %% kanban:settings\n```\n{\"kanban-plugin\":\"basic\"}\n```\n%%\n";
    let out = run(text);
    assert_eq!(out, text, "{out}");
}

#[test]
fn modified_property_is_set_and_lines_are_mapped() {
    let out = lint(
        "a\n\n\n\nb\n",
        &LintRules::default(),
        Some(("upraveno", "2026-11-12 10:00")),
    );
    assert_eq!(out.text, "---\nupraveno: 2026-11-12 10:00\n---\na\n\nb\n");
    // Řádek „b“ (4) je teď 5., smazané prázdné řádky připadnou na „b“.
    assert_eq!(out.map_line(0), 3);
    assert_eq!(out.map_line(2), 5);
    assert_eq!(out.map_line(4), 5);
    let out = lint(
        "---\nupraveno: x\n---\ntext\n",
        &LintRules::default(),
        Some(("upraveno", "y")),
    );
    assert_eq!(out.text, "---\nupraveno: y\n---\ntext\n");
    assert_eq!(out.map_line(3), 3);
    // Kurzor pod nadpisem zůstane na svém řádku, ne na vloženém prázdném.
    let out = lint("# A\ntext\n", &LintRules::default(), None);
    assert_eq!(out.text, "# A\n\ntext\n");
    assert_eq!(out.map_line(1), 2);
    // Vložené řádky před seznamem a kódem kurzor nepřesunou mimo jeho řádek.
    let text = "úvod\n- a\n- b\nkonec\n```\nkód\n```\n";
    let out = lint(text, &LintRules::default(), None);
    let input: Vec<&str> = text.lines().collect();
    let output: Vec<&str> = out.text.lines().collect();
    for (line, content) in input.iter().enumerate() {
        assert_eq!(output[out.map_line(line)], *content, "{}", out.text);
    }
}

/// Všechny poznámky testovacího vaultu.
fn fixture_notes() -> Vec<(std::path::PathBuf, String)> {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vault"));
    let mut notes = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("složka").flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "md") {
                let text = std::fs::read_to_string(&path).expect("poznámka");
                notes.push((path, text));
            }
        }
    }
    assert!(notes.len() > 20, "{}", notes.len());
    notes
}

#[test]
fn fixture_vault_is_idempotent() {
    for (path, text) in fixture_notes() {
        let once = run(&text);
        let twice = run(&once);
        assert_eq!(once, twice, "{}", path.display());
    }
}

/// Výchozí pravidla nezmění význam: nadpisy, odkazy, tagy, úkoly a ID bloků zůstanou.
#[test]
fn fixture_vault_keeps_meaning() {
    for (path, text) in fixture_notes() {
        let out = run(&text);
        let before = crate::parse(&text);
        let after = crate::parse(&out);
        let headings = |d: &crate::Document| {
            d.headings
                .iter()
                .map(|h| (h.level, h.text.clone()))
                .collect::<Vec<_>>()
        };
        let links = |d: &crate::Document| {
            d.links
                .iter()
                .map(|l| (l.kind, l.target.clone(), l.heading.clone(), l.alias.clone()))
                .collect::<Vec<_>>()
        };
        let tasks = |d: &crate::Document| {
            d.tasks
                .iter()
                .map(|t| (t.status, t.text.clone()))
                .collect::<Vec<_>>()
        };
        let tags = |d: &crate::Document| d.tags.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        let ids =
            |d: &crate::Document| d.block_ids.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
        let name = path.display();
        // MD018 a MD020 udělají nadpis z „##Nadpis“ a „##Nadpis##“; jiné nadpisy nepřibudou.
        let created = |level: u8, title: &str| {
            let hashes = "#".repeat(usize::from(level));
            text.lines().any(|l| {
                l.trim_start() == format!("{hashes}{title}")
                    || l.trim_start().starts_with(&format!("{hashes}{title}#"))
            })
        };
        let after_headings: Vec<_> = headings(&after)
            .into_iter()
            .filter(|(level, title)| !created(*level, title))
            .collect();
        assert_eq!(headings(&before), after_headings, "{name}");
        assert_eq!(links(&before), links(&after), "{name}");
        assert_eq!(tasks(&before), tasks(&after), "{name}");
        assert_eq!(tags(&before), tags(&after), "{name}");
        assert_eq!(ids(&before), ids(&after), "{name}");
        let properties = |d: &crate::Document| d.frontmatter.as_ref().map(|f| f.properties.clone());
        assert_eq!(properties(&before), properties(&after), "{name}");
        // MD034 udělá z holé adresy odkaz: odkazů mimo vault může jen přibýt.
        let urls = |d: &crate::Document| d.urls.iter().map(|u| u.url.clone()).collect::<Vec<_>>();
        let after_urls = urls(&after);
        assert!(
            urls(&before).iter().all(|u| after_urls.contains(u)),
            "{name}"
        );
    }
}

/// Ukázka každého pravidla ve fixtuře `Údržba.md`.
#[test]
fn maintenance_fixture_shows_every_rule() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/vault/Údržba.md"
    );
    let text = std::fs::read_to_string(path).expect("fixtura");
    // Fixtura ukazuje i pravidla vypnutá ve výchozím stavu (MD018, MD020, MD037).
    let rules = LintRules {
        heading_missing_space: true,
        closed_heading_missing_space: true,
        emphasis_space: true,
        ..LintRules::default()
    };
    let lint_all = |t: &str| lint(t, &rules, None).text;
    let out = lint_all(&text);
    // Výchozí pravidla je nechají beze změny.
    let default = run(&text);
    for kept in [
        "\n##Bez mezery\n",
        "\n##Uzavřený##\n",
        "mezerami ** tučně **,",
    ] {
        assert!(default.contains(kept), "{kept:?} chybí:\n{default}");
    }
    for (before, after) in [
        // MD004, MD030
        ("*   Linter:", "* Linter:"),
        ("\n- odrážka\n", "\n* odrážka\n"),
        // MD009: zalomení zůstane jako dvě mezery, na konci odstavce zmizí.
        ("zalomení,   \nlinter", "zalomení,  \nlinter"),
        ("ořízne.   \n", "ořízne.\n"),
        // MD007
        ("\n     - vnořená", "\n  * vnořená"),
        // MD010
        ("Text\ts tabulátorem", "Text s tabulátorem"),
        // MD018
        ("\n##Bez mezery\n", "\n## Bez mezery\n"),
        // MD019
        ("\n##  Dvě mezery\n", "\n## Dvě mezery\n"),
        // MD020
        ("\n##Uzavřený##\n", "\n## Uzavřený ##\n"),
        // MD021
        ("\n## Široký  ##\n", "\n## Široký ##\n"),
        // MD023
        ("\n  ## Odsazený\n", "\n## Odsazený\n"),
        // MD027
        (">  Citace", "> Citace"),
        // MD029
        ("1. první\n3. druhý\n", "1. první\n2. druhý\n"),
        // MD005
        ("\n 3. třetí", "\n3. třetí"),
        // MD031
        ("Před kódem:\n```", "Před kódem:\n\n```"),
        // MD032
        ("Před seznamem:\n- ", "Před seznamem:\n\n* "),
        // MD058
        ("Před tabulkou:\n|", "Před tabulkou:\n\n|"),
        // MD034
        ("na https://example.com.", "na <https://example.com>."),
        // MD037
        ("** tučně **", "**tučně**"),
        // MD038
        ("`  kód  `", "`kód`"),
        // MD039
        (
            "[ odkaz ](https://example.com)",
            "[odkaz](https://example.com)",
        ),
        // MD049
        ("_jiná kurzíva_", "*jiná kurzíva*"),
        // MD050
        ("__jiné tučné__", "**jiné tučné**"),
    ] {
        assert!(text.contains(before), "fixtura nemá {before:?}");
        assert!(out.contains(after), "{after:?} chybí ve výsledku:\n{out}");
    }
    // MD012, MD022 a MD047: nejvýš jeden prázdný řádek, nadpisy oddělené, jeden konec řádku.
    assert!(text.contains("\n\n\n\n") && !out.contains("\n\n\n"));
    assert!(text.contains(".\n## Skládání") && out.contains(".\n\n## Skládání poznámek\n\n"));
    assert!(
        text.ends_with(".\n\n") && out.ends_with("tučné**.\n"),
        "{out}"
    );
    // Odsazený kód a tag zůstanou.
    let code = "\n    * položka v kódu   \n    další řádek kódu   \n";
    assert!(text.contains(code) && out.contains(code), "{out}");
    assert!(out.contains("\n#tag-v-údržbě\n"), "{out}");
    // Druhý průchod nic nezmění.
    assert_eq!(lint_all(&out), out);
    assert_eq!(run(&default), default);
}

/// Kresby Excalidraw a nástěnky Kanban patří pluginům Obsidianu: linter je nemění vůbec,
/// ani nepřidá čas úpravy do frontmatteru.
#[test]
fn plugin_files_stay_unchanged() {
    let drawing = "---\n\nexcalidraw-plugin: parsed\ntags: [excalidraw]\n\n---\n\
        ==⚠  Switch to EXCALIDRAW VIEW ==\n\n\n\
        # Excalidraw Data\n## Text Elements\nText   ^abc123\n\n\n\
        %%\n## Drawing\n```compressed-json\nN4KAkARALgngDg\n```\n%%";
    let board = "---\nkanban-plugin: basic\n---\n\n## K udělání\n\n- [ ] A\n\
        \tpokračování\n* [ ] B\n\n## Hotovo\n\n**Complete**\n- [x] C\n\n\n\
        %% kanban:settings\n```\n{\"kanban-plugin\":\"basic\"}\n```\n%%";
    for text in [drawing, board] {
        assert!(is_plugin_data(text), "{text}");
        let out = lint(
            text,
            &LintRules::default(),
            Some(("upraveno", "2026-12-18 10:00")),
        );
        assert_eq!(out.text, text);
        assert_eq!(out.map_line(3), 3);
    }
    // Stejný obsah bez klíče pluginu linter upraví.
    let plain = board.replace("kanban-plugin: basic\n", "typ: nástěnka\n");
    assert!(!is_plugin_data(&plain));
    assert_ne!(run(&plain), plain);
    // Klíč pluginu jen v textu (ne ve frontmatteru) poznámku nechrání.
    assert!(!is_plugin_data("Text\n\nkanban-plugin: basic\n"));
}

/// Kresby a nástěnka v testovacím vaultu zůstanou beze změny.
#[test]
fn fixture_plugin_files_stay_unchanged() {
    let mut seen = 0;
    for (path, text) in fixture_notes() {
        let name = path.to_string_lossy().to_lowercase();
        if name.ends_with(".excalidraw.md") || crate::is_kanban(&text) {
            assert!(is_plugin_data(&text), "{}", path.display());
            assert_eq!(run(&text), text, "{}", path.display());
            seen += 1;
        }
    }
    assert!(seen >= 3, "{seen}");
}

/// Seznam začínající pětkou ve fixtuře `Základy.md` je samostatný (oddělený odstavcem) a linter
/// jeho čísla nemění: MD029 nepřečísluje seznam, který nezačíná 0 ani 1.
#[test]
fn list_starting_with_five_stays_in_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/vault/Základy.md"
    );
    let text = std::fs::read_to_string(path).expect("fixtura");
    let sample = "\n\n5. seznam začínající pětkou\n6. pokračuje\n";
    assert!(text.contains(sample), "fixtura nemá ukázku");
    assert!(run(&text).contains(sample), "{}", run(&text));
    // Samostatný seznam: parser ho čte jako nový číslovaný seznam od 5.
    let starts: Vec<u64> = pulldown_cmark::Parser::new(&text)
        .filter_map(|event| match event {
            pulldown_cmark::Event::Start(pulldown_cmark::Tag::List(Some(n))) => Some(n),
            _ => None,
        })
        .collect();
    assert!(starts.contains(&5), "{starts:?}");
}
