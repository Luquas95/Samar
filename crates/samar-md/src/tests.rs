use super::*;

fn names(doc: &Document) -> Vec<&str> {
    doc.tags.iter().map(|t| t.name.as_str()).collect()
}

#[test]
fn wikilinks_with_all_parts() {
    let text = "[[A]] [[B|alias]] [[C#Nadpis]] [[D#^blok|x]] [[#Tady]] ![[E]]";
    let doc = parse(text);
    let l = &doc.links;
    assert_eq!(l.len(), 6);
    assert_eq!((l[0].kind, l[0].target.as_str()), (LinkKind::Wiki, "A"));
    assert_eq!(l[1].alias.as_deref(), Some("alias"));
    assert_eq!(l[2].heading.as_deref(), Some("Nadpis"));
    assert_eq!(l[3].block.as_deref(), Some("blok"));
    assert_eq!(l[3].alias.as_deref(), Some("x"));
    assert_eq!(
        (l[4].target.as_str(), l[4].heading.as_deref()),
        ("", Some("Tady"))
    );
    assert_eq!(l[5].kind, LinkKind::Embed);
    assert_eq!(&text[l[5].range.clone()], "![[E]]");
    assert_eq!(&text[l[1].range.clone()], "[[B|alias]]");
}

#[test]
fn escaped_and_code_wikilinks_are_ignored() {
    let doc = parse("\\[\\[ne]] `[[kód]]` [[ano]]\n\n```\n[[blok]] #tag\n```\n");
    assert_eq!(doc.links.len(), 1);
    assert_eq!(doc.links[0].target, "ano");
    assert!(doc.tags.is_empty());
}

#[test]
fn links_in_columns_and_map_blocks_are_links() {
    let doc = parse(
        "```columns\nText s [[Základy]].\n---\nDruhý\n```\n\n```map\nmarker: 50, 14 | Praha | [[Mapy]]\n```\n\n```rust\n[[ne]]\n```\n",
    );
    let targets: Vec<&str> = doc.links.iter().map(|l| l.target.as_str()).collect();
    assert_eq!(targets, ["Základy", "Mapy"]);
}

#[test]
fn markdown_links_skip_external_and_decode() {
    let doc = parse(
        "[a](Prázdná%20poznámka.md) [b](https://x.cz) ![c](obr.png) [d](mailto:a@b.cz) [e](N.md#H)",
    );
    let targets: Vec<_> = doc
        .links
        .iter()
        .map(|l| (l.kind, l.target.as_str()))
        .collect();
    assert_eq!(
        targets,
        [
            (LinkKind::Markdown, "Prázdná poznámka.md"),
            (LinkKind::Embed, "obr.png"),
            (LinkKind::Markdown, "N.md"),
        ]
    );
    assert_eq!(doc.links[2].heading.as_deref(), Some("H"));
    let urls: Vec<_> = doc.urls.iter().map(|u| u.url.as_str()).collect();
    assert_eq!(urls, ["https://x.cz", "mailto:a@b.cz"]);
    let doc = parse("<https://samar.cz/a> <user@user.abc>");
    let urls: Vec<_> = doc.urls.iter().map(|u| u.url.as_str()).collect();
    assert_eq!(urls, ["https://samar.cz/a", "mailto:user@user.abc"]);
    assert!(doc.links.is_empty());
}

#[test]
fn tags_nested_and_not_in_headings_or_numbers() {
    let doc = parse("# Nadpis\n\n#projekt/samar a #tag, #2026 a/#ne [x](a#b) #č-1\n");
    assert_eq!(names(&doc), ["projekt/samar", "tag", "č-1"]);
}

#[test]
fn frontmatter_properties_and_tags() {
    let text =
        "---\ntitle: Ahoj\naliases:\n  - A\n  - B\ntags: [x/y, z]\ncount: 3\n---\n# Text #t\n";
    let doc = parse(text);
    let fm = doc.frontmatter.as_ref().unwrap();
    assert_eq!(fm.error, None);
    assert_eq!(fm.get("aliases").unwrap().values, ["A", "B"]);
    assert_eq!(fm.get("count").unwrap().values, ["3"]);
    assert_eq!(
        &text[fm.range.clone()],
        &text[..text.find("# Text").unwrap()]
    );
    assert_eq!(names(&doc), ["t", "x/y", "z"]);
    assert_eq!(doc.headings[0].text, "Text #t");
    assert_eq!(doc.headings[0].range.start, text.find("# Text").unwrap());
}

#[test]
fn broken_frontmatter_is_reported_not_fatal() {
    let doc = parse("---\na: [\n---\n[[X]]\n");
    assert!(doc.frontmatter.unwrap().error.is_some());
    assert_eq!(doc.links.len(), 1);
}

#[test]
fn unclosed_frontmatter_is_plain_text() {
    let doc = parse("---\nnic\n\n[[X]]");
    assert!(doc.frontmatter.is_none());
    assert_eq!(doc.links.len(), 1);
}

#[test]
fn tasks_with_status_and_metadata() {
    let text = "- [ ] Úkol 📅 2026-11-01 ⏫ 🔁 every week ⏳ 2026-10-25\n- [/] Rozpracovaný\n- [x] Hotový ✅ 2026-10-22\n- [ ]bez mezery\n- obyčejný\n";
    let doc = parse(text);
    assert_eq!(doc.tasks.len(), 3);
    let t = &doc.tasks[0];
    assert_eq!(t.title, "Úkol");
    assert_eq!(t.due.as_deref(), Some("2026-11-01"));
    assert_eq!(t.scheduled.as_deref(), Some("2026-10-25"));
    assert_eq!(t.recurrence.as_deref(), Some("every week"));
    assert_eq!(t.priority, Some(Priority::High));
    assert_eq!(doc.tasks[1].status, '/');
    assert!(doc.tasks[2].is_done());
    assert_eq!(doc.tasks[2].done.as_deref(), Some("2026-10-22"));
    assert_eq!(doc.tasks[2].line, 2);
}

#[test]
fn nested_numbered_and_quoted_tasks() {
    let doc =
        parse("- [ ] Rodič\n  - [x] Dítě\n    - [ ] Vnouče\n\n1. [ ] Číslo\n\n> - [ ] Citace\n");
    let depth: Vec<_> = doc
        .tasks
        .iter()
        .map(|t| (t.title.as_str(), t.depth, t.parent))
        .collect();
    assert_eq!(
        depth,
        [
            ("Rodič", 0, None),
            ("Dítě", 1, Some(0)),
            ("Vnouče", 2, Some(1)),
            ("Číslo", 0, None),
            ("Citace", 0, None),
        ]
    );
}

#[test]
fn tasks_in_code_blocks_are_ignored() {
    assert!(parse("```\n- [ ] ne\n```\n").tasks.is_empty());
}

#[test]
fn block_ids_and_blocks() {
    let text = "Odstavec ^cil\n\n| a |\n|---|\n| b |\n\n```rust\nkód ^ne\n```\n";
    let doc = parse(text);
    assert_eq!(doc.block_ids.len(), 1);
    assert_eq!(doc.block_ids[0].id, "cil");
    assert_eq!(&text[doc.block_ids[0].range.clone()], "^cil");
    let kinds: Vec<_> = doc.blocks.iter().map(|b| b.kind.clone()).collect();
    assert_eq!(kinds[0], BlockKind::Paragraph);
    assert_eq!(kinds[1], BlockKind::Table);
    assert_eq!(
        kinds[2],
        BlockKind::CodeBlock {
            language: Some("rust".into())
        }
    );
}

#[test]
fn positions_are_byte_offsets_after_multibyte_text() {
    let text = "Příliš žluťoučký [[Kůň]] #žába\n";
    let doc = parse(text);
    assert_eq!(&text[doc.links[0].range.clone()], "[[Kůň]]");
    assert_eq!(&text[doc.tags[0].range.clone().unwrap()], "#žába");
}

#[test]
fn parses_whole_fixture_vault() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let odkazy = std::fs::read_to_string(dir.join("Odkazy.md")).unwrap();
    let doc = parse(&odkazy);
    assert!(doc.links.iter().any(|l| l.target == "Ještě neexistuje"));
    assert!(
        doc.links
            .iter()
            .any(|l| l.block.as_deref() == Some("cil-bloku"))
    );
    assert_eq!(doc.block_ids.len(), 1);
    assert!(names(&doc).contains(&"test/odkazy"));
    let ukoly = std::fs::read_to_string(dir.join("Úkoly.md")).unwrap();
    assert!(parse(&ukoly).tasks.len() >= 25);
}

/// Každý blok kódu ve fixtuře `Kód.md`, jehož jazyk známe, má zvýrazněné úseky; blok bez jazyka
/// a s neznámým jazykem zůstane obarvený jako obyčejný kód.
#[test]
fn code_fixture_blocks_are_highlighted_by_language() {
    use crate::{Class, LineBlock, State, analyze_line};

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let text = std::fs::read_to_string(dir.join("Kód.md")).unwrap();
    let mut state = State::Normal;
    // (jazyk bloku, počet zvýrazněných úseků, počet řádků kódu)
    let mut blocks: Vec<(Option<String>, usize, usize)> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let (marks, next) = analyze_line(line, state, index == 0);
        match marks.block {
            Some(LineBlock::FenceOpen) => blocks.push((marks.code_language, 0, 0)),
            Some(LineBlock::Code) => {
                if let Some(block) = blocks.last_mut() {
                    block.2 += 1;
                    block.1 += marks
                        .segments
                        .iter()
                        .filter(|s| matches!(s.style.class, Class::Token(_)))
                        .count();
                }
            }
            _ => {}
        }
        state = next;
    }
    let languages: Vec<&str> = blocks.iter().filter_map(|b| b.0.as_deref()).collect();
    for expected in [
        "bash",
        "yaml",
        "javascript",
        "rust",
        "html",
        "ini",
        "toml",
        "env",
        "php",
        "typescript",
        "json",
        "sql",
    ] {
        assert!(languages.contains(&expected), "{expected} chybí ve fixtuře");
    }
    for (language, tokens, lines) in &blocks {
        assert!(*lines > 0, "{language:?}");
        match language.as_deref() {
            None => assert_eq!(*tokens, 0, "{language:?}"),
            Some(language) => assert!(*tokens > 0, "{language} nemá zvýrazněné úseky"),
        }
    }
}

#[test]
fn links_and_tags_inside_comments_are_ignored() {
    let doc = parse(
        "Text [[Viditelná]] %%skrytý [[Odkaz]] #skryty%% dál #viditelny\n\n\
         %%\nblok [[Jiný]] #taky-skryty\n%%\n\n`%% [[v kódu]] %%` [[Za]]\n",
    );
    let targets: Vec<_> = doc.links.iter().map(|l| l.target.as_str()).collect();
    assert_eq!(targets, ["Viditelná", "Za"]);
    let tags: Vec<_> = doc.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(tags, ["viditelny"]);
}

/// Bloky `toc` ve fixtuře mají volby a nadpisy poznámky z nich dají obsah.
#[test]
fn toc_fixture_lists_its_chapters() {
    use crate::{LineBlock, State, TocOptions, analyze_line, toc_items};

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let text = std::fs::read_to_string(dir.join("Lišty a osnova.md")).unwrap();
    let mut state = State::Normal;
    let mut headings = Vec::new();
    let mut toc_lines: Vec<Vec<String>> = Vec::new();
    let mut in_toc = false;
    for (index, line) in text.lines().enumerate() {
        let (marks, next) = analyze_line(line, state, index == 0);
        if let Some(level) = marks.heading {
            headings.push((index, level, line.trim_start_matches('#').trim().to_owned()));
        }
        match marks.block {
            Some(LineBlock::FenceOpen) => {
                in_toc = marks.code_language.as_deref() == Some("toc");
                if in_toc {
                    toc_lines.push(Vec::new());
                }
            }
            Some(LineBlock::Code) if in_toc => {
                if let Some(block) = toc_lines.last_mut() {
                    block.push(line.to_owned());
                }
            }
            _ => {}
        }
        state = next;
    }
    assert_eq!(toc_lines.len(), 2);
    let options = TocOptions::parse(toc_lines[0].iter().map(String::as_str));
    let items: Vec<String> = toc_items(&headings, &options)
        .into_iter()
        .map(|item| item.text)
        .collect();
    assert_eq!(
        items,
        [
            "1. První kapitola",
            "1. Podkapitola",
            "2. Druhá kapitola",
            "3. Bez obsahu"
        ]
    );
    let options = TocOptions::parse(toc_lines[1].iter().map(String::as_str));
    assert!(toc_items(&headings, &options).is_empty());
}

/// Fixtura `Nástěnka.md` je nástěnka pluginu Kanban se třemi sloupci.
#[test]
fn kanban_fixture_parses() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let text = std::fs::read_to_string(dir.join("Nástěnka.md")).unwrap();
    assert!(is_kanban(&text));
    let board = Board::parse(&text);
    let cards: Vec<usize> = board.lanes.iter().map(|l| l.cards.len()).collect();
    assert_eq!(cards, [3, 1, 2]);
    assert!(board.lanes[2].complete);
    assert_eq!(
        board.lanes[0].cards[1].text,
        "Kanban nad souborem\nformát pluginu Kanban"
    );
}
