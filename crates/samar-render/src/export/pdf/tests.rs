use super::flow::{Kind, Pages, lay_out};
use super::text::{Glyphs, Item};
use super::tree::{self, Block, Inline, Note, Shift, build, plain};
use super::*;
use crate::export::Image;
use crate::math::tests::PANIC;

fn no_images(_: &str) -> Option<Image> {
    None
}

fn png(width: u32, height: u32) -> Vec<u8> {
    resvg::tiny_skia::Pixmap::new(width, height)
        .and_then(|pixmap| pixmap.encode_png().ok())
        .expect("PNG")
}

fn images(target: &str) -> Option<Image> {
    let bytes = match target {
        "obr.png" => png(200, 100),
        // Hlavička je v pořádku, data chybí.
        "vadny.png" => {
            let mut bytes = png(200, 100);
            bytes.truncate(45);
            bytes
        }
        "text.png" => b"tohle neni obrazek".to_vec(),
        _ => return None,
    };
    Some(Image {
        bytes,
        extension: "png".to_owned(),
    })
}

fn note(markdown: &str) -> Note {
    build(markdown, &images)
}

fn pages(markdown: &str) -> Pages {
    lay_out(&note(markdown)).expect("rozvržení")
}

/// Text stránky v pořadí kreslení; úseky na různých řádcích oddělí mezera.
fn page_text(pages: &Pages, index: usize) -> String {
    let mut out = String::new();
    let mut last = 0.0;
    for placed in &pages.pages[index] {
        if let Item::Glyphs(Glyphs { y, text, .. }) = &placed.item {
            if *y != last && !out.is_empty() {
                out.push(' ');
            }
            last = *y;
            out.push_str(text);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text(pages: &Pages) -> String {
    let all: Vec<_> = (0..pages.pages.len())
        .map(|i| page_text(pages, i))
        .collect();
    all.join(" ")
}

fn count(pages: &Pages, kind: &Kind) -> usize {
    pages.nodes.iter().filter(|node| node.kind == *kind).count()
}

/// Text s vodorovnou polohou začátku a konce, všechny stránky.
fn spans(pages: &Pages) -> Vec<(f32, f32, &str)> {
    let items = pages.pages.iter().flatten();
    items
        .filter_map(|placed| match &placed.item {
            Item::Glyphs(run) => {
                let width: f32 = run.glyphs.iter().map(|glyph| glyph.x_advance).sum();
                Some((run.x, run.x + width * run.size, run.text.as_str()))
            }
            _ => None,
        })
        .collect()
}

fn page_count(pdf: &[u8]) -> usize {
    let pattern = b"/Type/Page/";
    let spaced = b"/Type /Page\n";
    pdf.windows(pattern.len())
        .filter(|window| *window == pattern)
        .count()
        .max(pdf.windows(spaced.len()).filter(|w| *w == spaced).count())
}

#[test]
fn an_empty_note_is_one_page() {
    for markdown in ["", "\n\n", "---\ntags: [a]\n---\n", "%% jen komentář %%\n"] {
        assert_eq!(pages(markdown).pages.len(), 1, "{markdown:?}");
        let pdf = to_pdf(markdown, "", &no_images).expect("PDF");
        assert!(pdf.starts_with(b"%PDF-"));
    }
}

#[test]
fn a_long_note_continues_on_more_pages() {
    let markdown = (0..200).fold(String::new(), |out, i| {
        out + &format!("Odstavec číslo {i}.\n\n")
    });
    let pages = pages(&markdown);
    assert!(
        (5..=8).contains(&pages.pages.len()),
        "{}",
        pages.pages.len()
    );
    let text = text(&pages);
    assert!((0..200).all(|i| text.contains(&format!("Odstavec číslo {i}."))));
    // Číslo stránky je na každé, i na poslední.
    assert!(page_text(&pages, 2).ends_with(" 3"));
    let pdf = to_pdf(&markdown, "Dlouhá", &no_images).expect("PDF");
    assert_eq!(page_count(&pdf), pages.pages.len());
}

#[test]
fn styles_links_and_marks_reach_the_tree() {
    let note = note(
        "**a *b*** ~~c~~ ==d== `e` [web](https://example.com) [zlo](javascript:alert(1)) \
         [kotva](#x) [[Poznámka|alias]] <user@user.abc> H~2~O x^2^",
    );
    let [Block::Paragraph(content)] = note.blocks.as_slice() else {
        panic!("{:?}", note.blocks);
    };
    let style = |wanted: &str| {
        content
            .iter()
            .find_map(|inline| match inline {
                Inline::Text(text, style) if text.trim() == wanted => Some(*style),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{wanted}: {content:?}"))
    };
    assert!(style("b").bold && style("b").italic && !style("a").italic);
    assert!(style("c").strike && style("d").mark && style("e").code);
    assert_eq!(style("web").link, Some(0));
    for plain in ["zlo", "kotva", "alias"] {
        assert!(style(plain).link.is_none() && style(plain).color.is_some());
    }
    assert_eq!(note.links, ["https://example.com", "mailto:user@user.abc"]);
}

#[test]
fn foreign_html_is_left_out_and_line_breaks_stay() {
    let note = note("Text ] [ $ * _ # <mark>a</mark><br>b <img src=x onerror=alert(1)>\n");
    let [Block::Paragraph(content)] = note.blocks.as_slice() else {
        panic!("{:?}", note.blocks);
    };
    assert_eq!(plain(content), "Text ] [ $ * _ # a b");
    assert!(content.iter().any(|inline| matches!(inline, Inline::Break)));
    let marked = |inline: &Inline| matches!(inline, Inline::Text(_, style) if style.mark);
    assert!(!content.iter().any(marked));
}

#[test]
fn tasks_have_boxes_and_other_items_bullets() {
    let note = note("- [x] a\n- [ ] b\n\n* c\n\n1. [x] d\n");
    let lists: Vec<_> = note
        .blocks
        .iter()
        .filter_map(|block| match block {
            Block::List { start, items } => Some((start, items)),
            _ => None,
        })
        .collect();
    let tasks = |items: &[tree::Item]| items.iter().map(|item| item.task).collect::<Vec<_>>();
    assert_eq!(tasks(lists[0].1), [Some(true), Some(false)]);
    assert_eq!(tasks(lists[1].1), [None]);
    // V číslovaném seznamu zůstane číslo a políčko je v textu.
    assert_eq!((*lists[2].0, tasks(lists[2].1)), (Some(1), vec![None]));
    assert!(matches!(
        lists[2].1[0].blocks.as_slice(),
        [Block::Paragraph(content)] if matches!(content[0], Inline::Task(true))
    ));
}

#[test]
fn list_markers_share_the_line_with_their_text() {
    let pages = pages("9. devět\n10. deset\n    - vnořená\n        - hlubší\n");
    assert_eq!(text(&pages), "9.devět 10.deset •vnořená ‣hlubší 1");
    // Čísla končí ve stejném sloupci.
    let spans = spans(&pages);
    let end = |label: &str| spans.iter().find(|span| span.2 == label).expect("číslo").1;
    assert!((end("9.") - end("10.")).abs() < 0.1);
}

#[test]
fn footnotes_are_numbered_by_the_first_reference() {
    let note =
        note("A[^x] b[^y] c[^x].\n\n[^y]: Druhá[^z].\n[^x]: První.\n[^z]: Třetí.\n[^n]: Nikde.\n");
    let contents: Vec<_> = note
        .footnotes
        .iter()
        .map(|blocks| match blocks.as_slice() {
            [Block::Paragraph(content)] => plain(content),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(contents, ["První.", "Druhá.", "Třetí."]);
    let [Block::Paragraph(content)] = note.blocks.as_slice() else {
        panic!("{:?}", note.blocks);
    };
    let numbers: Vec<_> = content
        .iter()
        .filter_map(|inline| match inline {
            Inline::Text(text, style) if style.shift == Shift::Super => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, ["1", "2", "1"]);
}

#[test]
fn broken_and_panicking_formulas_do_not_stop_the_export() {
    let markdown = format!(
        "Začátek ${PANIC}$ a $\\neznamy{{a}}$.\n\n$${PANIC}$$\n\n$$\\rule{{99999em}}{{99999em}}$$\n\nKonec $x^2$.\n"
    );
    let pages = pages(&markdown);
    let text = text(&pages);
    for part in [
        "Začátek",
        PANIC,
        r"\neznamy{a}",
        r"\rule{99999em}{99999em}",
        "Konec",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(text.matches(PANIC).count(), 2, "{text}");
    let pdf = to_pdf(&markdown, "", &no_images).expect("PDF");
    assert!(pdf.starts_with(b"%PDF-"));
}

#[test]
fn a_broken_formula_stays_as_source_code() {
    let note = note("Dobrý $x^2$ a vadný $\\jiny{x}$.\n\n$$\\neznamy{x}$$\n\n$$y$$\n");
    let [
        Block::Paragraph(first),
        Block::Paragraph(second),
        Block::Formula(_),
    ] = note.blocks.as_slice()
    else {
        panic!("{:?}", note.blocks);
    };
    assert!(first.iter().any(|inline| matches!(inline, Inline::Math(_))));
    let code = |content: &[Inline], source: &str| {
        content.iter().any(
            |inline| matches!(inline, Inline::Text(text, style) if style.code && text == source),
        )
    };
    assert!(code(first, "\\jiny{x}"), "{first:?}");
    assert!(code(second, "\\neznamy{x}"), "{second:?}");
}

#[test]
fn a_display_formula_splits_its_paragraph() {
    let note = note("před $$x$$ za\n\n# Nadpis $$y$$\n");
    assert!(matches!(
        note.blocks.as_slice(),
        [
            Block::Paragraph(_),
            Block::Formula(_),
            Block::Paragraph(_),
            Block::Heading { .. }
        ]
    ));
}

#[test]
fn missing_and_broken_images_leave_their_name() {
    let blocks = |markdown: &str| {
        let note = note(markdown);
        match note.blocks.as_slice() {
            [Block::Paragraph(content)] => (plain(content), note.pictures.len()),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(blocks("![[neni.png|50]]"), ("[neni.png]".to_owned(), 0));
    assert_eq!(blocks("![popis](neni.png)"), ("[popis]".to_owned(), 0));
    assert_eq!(blocks("![popis](text.png)"), ("[popis]".to_owned(), 0));
    // Stejný obrázek podruhé se nenačítá znovu.
    let twice = note("![[obr.png]] ![[obr.png]]");
    assert_eq!((twice.blocks.len(), twice.pictures.len()), (2, 1));
    // Poškozená data se poznají až při zápisu a export kvůli nim neselže.
    for markdown in ["![[vadny.png]]", "text ![[vadny.png]] ![[obr.png]]"] {
        assert!(to_pdf(markdown, "", &images).is_ok(), "{markdown}");
    }
}

#[test]
fn an_unknown_glyph_does_not_stop_the_export() {
    let markdown =
        "Znaky 漢字 😀 \u{10FFFD} a \u{fffc} konec.\n\n`漢`\n\n```\n😀\u{7}\n```\n\n$漢$\n";
    let text = text(&pages(markdown));
    // Glyf písmo nemá, text ale v PDF zůstává k hledání.
    assert!(text.contains("漢字 😀"), "{text}");
    assert!(text.contains("\u{fffd} konec."), "{text}");
    assert!(to_pdf(markdown, "漢 😀", &no_images).is_ok());
}

#[test]
fn a_long_table_repeats_its_header_and_keeps_every_row() {
    let rows = (0..120).fold(String::new(), |out, i| {
        out + &format!("| řádek{i} | {i} |\n")
    });
    let pages = pages(&format!("| Jméno | Počet |\n|:--|--:|\n{rows}"));
    assert!(pages.pages.len() >= 3);
    for index in 0..pages.pages.len() {
        let text = page_text(&pages, index);
        assert!(text.starts_with("JménoPočet"), "{text}");
    }
    let text = text(&pages);
    assert!((0..120).all(|i| text.contains(&format!("řádek{i}{i}"))));
    // Pro čtečku je tabulka jedna a záhlaví má jen jednou.
    assert_eq!(count(&pages, &Kind::Table), 1);
    assert_eq!(count(&pages, &Kind::HeadCell), 2);
    assert_eq!(count(&pages, &Kind::Row), 121);
}

#[test]
fn a_row_taller_than_a_page_is_split() {
    let long = "slovo ".repeat(3_000);
    let pages = pages(&format!(
        "| A | B |\n|---|---|\n| {long} | b |\n| c | d |\n"
    ));
    assert!(pages.pages.len() >= 3);
    assert_eq!(text(&pages).matches("slovo").count(), 3_000);
    inside(&pages);
}

/// Text ani podklady nepřesahují stránku.
fn inside(pages: &Pages) {
    for (left, right, text) in spans(pages) {
        assert!(
            left >= 0.0 && right <= flow::PAGE_WIDTH,
            "{left}–{right}: {text:?}"
        );
    }
    for placed in pages.pages.iter().flatten() {
        let bottom = match &placed.item {
            Item::Glyphs(run) => run.y,
            Item::Rect { y, height, .. } | Item::Image { y, height, .. } => y + height,
            Item::Formula { y, .. } => *y,
            Item::Link { .. } => continue,
        };
        assert!((0.0..=flow::PAGE_HEIGHT).contains(&bottom), "{placed:?}");
    }
}

#[test]
fn nothing_runs_off_the_page() {
    let word = "nedělitelnéslovo".repeat(40);
    let columns = 30;
    let wide = format!(
        "|{}\n|{}\n|{}\n",
        " záhlaví |".repeat(columns),
        "---|".repeat(columns),
        " hodnota |".repeat(columns)
    );
    let nested = (0..60).fold(String::new(), |out, i| {
        out + &"  ".repeat(i) + "- položka\n"
    });
    let quotes = format!("{} hluboko\n", ">".repeat(200));
    let formula = format!("$${}$$\n", "x + ".repeat(200) + "x");
    for markdown in [
        word.clone(),
        format!("# {word}\n"),
        format!("> [!note] {word}\n> {word}\n"),
        format!("```\n{word}\n```\n"),
        format!("| a | {word} |\n|---|---|\n| b | {word} |\n"),
        wide,
        nested,
        quotes,
        formula,
        "| ![[obr.png]] | ![[obr.png]] | ![[obr.png]] | ![[obr.png]] |\n|---|---|---|---|\n".into(),
    ] {
        inside(&pages(&markdown));
        assert!(to_pdf(&markdown, "", &images).is_ok());
    }
}

#[test]
fn a_heading_never_stays_alone_at_the_bottom() {
    for lines in 30..60 {
        let markdown = "řádek\n\n".repeat(lines) + "## Konec\n\nText pod nadpisem.\n";
        let pages = pages(&markdown);
        let last = page_text(&pages, pages.pages.len() - 1);
        assert_eq!(
            last.contains("Konec"),
            last.contains("Text pod nadpisem."),
            "{lines}: {last}"
        );
    }
    // Ani nad obrázkem, který se pod něj nevejde.
    let pages = pages(&("řádek\n\n".repeat(32) + "## Konec\n\n![[obr.png]]\n"));
    assert_eq!(pages.pages.len(), 2);
    assert_eq!(pages.headings[0].page, 1);
}

#[test]
fn headings_make_the_outline_and_the_structure() {
    let pages =
        pages("# Jedna\n\n## Dvě $x$\n\n> citace\n\n- a\n- b\n\n[web](https://example.com)\n");
    let titles: Vec<_> = pages
        .headings
        .iter()
        .map(|heading| (heading.level, heading.text.as_str(), heading.page))
        .collect();
    assert_eq!(titles, [(1, "Jedna", 0), (2, "Dvě x", 0)]);
    assert_eq!(count(&pages, &Kind::Quote), 1);
    assert_eq!(count(&pages, &Kind::ListItem), 2);
    assert_eq!(count(&pages, &Kind::Link), 1);
    assert_eq!(count(&pages, &Kind::Formula("x".to_owned())), 1);
}

#[test]
fn code_is_highlighted_and_mermaid_becomes_a_picture() {
    let note = note("```mermaid\ngraph TD\nA-->B\n```\n\n```rust\nfn main() {}\n```\n");
    assert!(matches!(
        note.blocks.as_slice(),
        [Block::Diagram(0), Block::Code { language, .. }] if language == "rust"
    ));
    let pages = lay_out(&note).expect("rozvržení");
    let colors: std::collections::HashSet<_> = pages.pages[0]
        .iter()
        .filter_map(|placed| match &placed.item {
            Item::Glyphs(run) => Some(run.color),
            _ => None,
        })
        .collect();
    assert!(colors.len() > 1);
    assert!(text(&pages).contains("fn main() {}"));
}

#[test]
fn ligatures_and_right_to_left_text_keep_their_letters() {
    let markdown = "fialka, office, afinní; Příliš žluťoučký kůň; שלום עולם";
    let text = text(&pages(markdown));
    for word in ["fialka", "office", "afinní", "žluťoučký kůň", "שלום"] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

#[test]
fn a_huge_table_ends_within_limits() {
    let rows = "| a | b |\n".repeat(5_000);
    let pdf = to_pdf(&format!("| x | y |\n|---|---|\n{rows}"), "", &no_images);
    assert!(pdf.is_ok());
}

#[test]
fn a_very_long_word_is_broken_in_reasonable_time() {
    let start = std::time::Instant::now();
    let markdown = "AVfi".repeat(25_000);
    let pages = pages(&markdown);
    assert!(pages.pages.len() > 10);
    inside(&pages);
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

/// Kolik rastrových obrázků a kreseb je v PDF; slovníky objektů se nekomprimují.
fn embedded(pdf: &[u8]) -> (usize, usize) {
    let count = |name: &str| {
        let compact = format!("/Subtype/{name}");
        let spaced = format!("/Subtype /{name}");
        let text = String::from_utf8_lossy(pdf);
        text.matches(&compact).count() + text.matches(&spaced).count()
    };
    (count("Image"), count("Form"))
}

fn drawings(target: &str) -> Option<Image> {
    let body = match target {
        "krivky.svg" => r#"<rect width="50" height="20" fill="red"/><text y="50">Text</text>"#,
        "filtr.svg" => {
            r##"<filter id="f"><feGaussianBlur stdDeviation="2"/></filter><rect width="50" height="20" filter="url(#f)"/>"##
        }
        "obri.svg" => &"<rect width='1' height='1'/>".repeat(60_000),
        "slozity.svg" => &format!(r#"<path d="M0 0{}"/>"#, "L9 9L0 5".repeat(150_000)),
        "vadny.svg" => "<rect",
        _ => return images(target),
    };
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">"#;
    Some(Image {
        bytes: format!("{head}{body}</svg>").into_bytes(),
        extension: "svg".to_owned(),
    })
}

#[test]
fn diagrams_and_svg_are_drawn_as_paths() {
    let export = |markdown: &str| to_pdf(markdown, "", &drawings).expect("export");
    assert_eq!(embedded(&export("![[obr.png]]")).1, 0);
    assert!(embedded(&export("![[obr.png]]")).0 > 0, "počítání obrázků");
    let diagram = export("```mermaid\ngraph TD\nA[Začátek]-->|popis|B\n```\n");
    assert_eq!(embedded(&diagram), (0, 1));
    // Popis pro čtečky zůstává.
    assert!(String::from_utf8_lossy(&diagram).contains("/Alt"));
    // Opakovaný obrázek je v PDF jednou.
    let twice = export("![[krivky.svg]] a ![[krivky.svg]]\n\n![[krivky.svg]]\n");
    assert_eq!(embedded(&twice), (0, 1));
}

#[test]
fn svg_beyond_the_conversion_falls_back_to_a_raster() {
    let export = |markdown: &str| to_pdf(markdown, "", &drawings).expect("export");
    for name in ["filtr.svg", "slozity.svg"] {
        let (images, forms) = embedded(&export(&format!("![[{name}]]")));
        assert!(images > 0 && forms == 0, "{name}");
    }
    // Poškozené a příliš velké SVG zůstane jako název, export neselže.
    for name in ["vadny.svg", "obri.svg"] {
        let note = build(&format!("![[{name}]]"), &drawings);
        assert!(note.pictures.is_empty(), "{name}");
        assert_eq!(embedded(&export(&format!("![[{name}]]"))), (0, 0));
    }
}

#[test]
fn drawings_keep_the_size_of_the_raster() {
    let size = |markdown: &str| {
        let note = build(markdown, &drawings);
        (note.pictures[0].width, note.pictures[0].height)
    };
    for name in ["krivky.svg", "filtr.svg"] {
        // 1 px je 0,75 bodu.
        assert_eq!(size(&format!("![[{name}]]")), (150.0, 75.0), "{name}");
        assert_eq!(size(&format!("![[{name}|100]]")), (75.0, 37.5), "{name}");
    }
    let source = "graph TD\nA-->B\n";
    let diagram = crate::mermaid::render_svg(source, &crate::export::paper_theme()).expect("SVG");
    let (width, height) = size(&format!("```mermaid\n{source}```\n"));
    assert!((width - diagram.width * 0.75).abs() < 0.01);
    assert!((height - diagram.height * 0.75).abs() < 0.01);
}
