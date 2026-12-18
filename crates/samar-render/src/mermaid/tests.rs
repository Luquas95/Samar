//! Regresní testy proti vzorkům z `fixtures/vault/Mermaid.md` a společné chování rendereru.

use super::*;

/// Bloky ` ```mermaid ` z markdownu.
fn blocks(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in markdown.lines() {
        match (&mut current, line.trim_start()) {
            (None, l) if l.starts_with("```mermaid") => current = Some(String::new()),
            (Some(body), l) if l.starts_with("```") => {
                out.push(std::mem::take(body));
                current = None;
            }
            (Some(body), _) => {
                body.push_str(line);
                body.push('\n');
            }
            _ => {}
        }
    }
    out
}

fn fixture_blocks() -> Vec<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/vault/Mermaid.md"
    );
    let text = std::fs::read_to_string(path).expect("fixture Mermaid.md");
    blocks(&text)
}

fn has_ink(image: &DiagramImage) -> bool {
    image.rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0)
}

#[test]
fn every_supported_block_from_the_fixture_vault_renders_to_svg_and_pixels() {
    let theme = Theme::amoled();
    let all = fixture_blocks();
    assert!(all.len() >= 16, "fixture má {} bloků", all.len());
    let mut rendered = 0;
    for source in &all {
        if !is_supported(source) {
            continue;
        }
        let first = source.lines().find(|l| !l.starts_with("%%")).unwrap_or("");
        let diagram = render_svg(source, &theme).unwrap_or_else(|e| panic!("{first}: {e}"));
        assert!(diagram.width > 40.0 && diagram.height > 20.0, "{first}");
        assert!(diagram.svg.starts_with("<svg"), "{first}");
        let image = render_image(source, &theme, 1.0).unwrap_or_else(|e| panic!("{first}: {e}"));
        assert!(has_ink(&image), "{first}: obrázek je prázdný");
        assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
        rendered += 1;
    }
    assert!(rendered >= 15, "vykresleno jen {rendered} bloků");
}

#[test]
fn fixture_covers_every_diagram_kind() {
    let kinds: Vec<Kind> = fixture_blocks().iter().filter_map(|b| kind(b)).collect();
    for wanted in [
        Kind::Flowchart,
        Kind::Sequence,
        Kind::Class,
        Kind::Er,
        Kind::C4,
        Kind::Architecture,
        Kind::State,
        Kind::Pie,
        Kind::Gantt,
        Kind::Timeline,
        Kind::Mindmap,
    ] {
        assert!(kinds.contains(&wanted), "ve fixture chybí {wanted:?}");
    }
}

#[test]
fn unsupported_types_report_an_error_instead_of_panicking() {
    let gantt = "journey\n    title Den\n    section A\n      Káva: 5: Já";
    assert!(!is_supported(gantt));
    assert!(matches!(
        render_svg(gantt, &Theme::amoled()),
        Err(MermaidError::Unsupported(kind)) if kind == "journey"
    ));
    assert!(matches!(
        render_svg("", &Theme::amoled()),
        Err(MermaidError::Syntax(_))
    ));
    assert!(matches!(
        render_svg("%% jen komentář", &Theme::amoled()),
        Err(MermaidError::Syntax(_))
    ));
}

#[test]
fn a_broken_flowchart_is_an_error_not_a_partial_diagram() {
    // Zbytek řádku se nesmí tiše zahodit, jinak se chybný zápis vykreslí jako jiný diagram (#131).
    for broken in [
        "flowchart LR\n  A --> -->> (((",
        "flowchart LR\n  A --> B -.- ",
        "flowchart TD\n  A -->",
    ] {
        assert!(
            matches!(
                render_svg(broken, &Theme::amoled()),
                Err(MermaidError::Syntax(_))
            ),
            "{broken}"
        );
    }
    assert!(
        render_svg(
            "flowchart LR\n  A --> B & C;\n  B -.->|ano| D",
            &Theme::amoled()
        )
        .is_ok()
    );
}

#[test]
fn kind_ignores_init_directive_comments_and_front_matter() {
    assert_eq!(
        kind("%%{init: {\"theme\": \"dark\"}}%%\nflowchart LR\nA-->B"),
        Some(Kind::Flowchart)
    );
    assert_eq!(
        kind("%% poznámka\n\n  sequenceDiagram\nA->>B: x"),
        Some(Kind::Sequence)
    );
    assert_eq!(
        kind("---\ntitle: X\n---\nerDiagram\nA ||--o{ B : x"),
        Some(Kind::Er)
    );
    assert_eq!(kind("graph TD\nA-->B"), Some(Kind::Flowchart));
    assert_eq!(kind("classDiagram-v2\nA <|-- B"), Some(Kind::Class));
}

#[test]
fn init_theme_variables_override_the_application_theme() {
    let plain = render_svg("flowchart LR\nA --> B", &Theme::amoled()).expect("diagram");
    let red = render_svg(
        "%%{init: {\"themeVariables\": {\"primaryBorderColor\": \"#ff0000\", \"primaryColor\": \"#110000\"}}}%%\nflowchart LR\nA --> B",
        &Theme::amoled(),
    )
    .expect("diagram");
    assert!(!plain.svg.contains("#ff0000"));
    assert!(red.svg.contains("#ff0000") && red.svg.contains("#110000"));
}

#[test]
fn theme_colors_reach_the_svg() {
    let theme = Theme {
        node_stroke: [1, 2, 3],
        ..Theme::amoled()
    };
    let d = render_svg("flowchart TD\nA --> B", &theme).expect("diagram");
    assert!(d.svg.contains("#010203"));
}

#[test]
fn font_size_scales_the_diagram() {
    let small = measure(
        "flowchart TD\nA[Dlouhý popisek uzlu] --> B",
        &Theme {
            font_size: 10.0,
            ..Theme::amoled()
        },
    )
    .expect("rozměr");
    let big = measure(
        "flowchart TD\nA[Dlouhý popisek uzlu] --> B",
        &Theme {
            font_size: 20.0,
            ..Theme::amoled()
        },
    )
    .expect("rozměr");
    assert!(big.0 > small.0 && big.1 > small.1);
}

#[test]
fn measure_matches_the_rendered_svg_and_is_cached() {
    let theme = Theme::amoled();
    let source = "flowchart TD\nA --> B";
    let (w, h) = measure(source, &theme).expect("rozměr");
    let d = render_svg(source, &theme).expect("diagram");
    assert_eq!((w, h), (d.width, d.height));
    assert_eq!(measure(source, &theme), Some((w, h)));
    assert_eq!(measure("journey\nx", &theme), None);
}

#[test]
fn scale_changes_pixel_size_but_not_the_diagram() {
    let theme = Theme::amoled();
    let one = render_image("pie\n\"A\" : 1\n\"B\" : 2", &theme, 1.0).expect("obrázek");
    let two = render_image("pie\n\"A\" : 1\n\"B\" : 2", &theme, 2.0).expect("obrázek");
    assert!(two.width >= one.width * 2 - 1 && two.height >= one.height * 2 - 1);
}

#[test]
fn png_export_has_the_png_signature() {
    let png = render_png("flowchart TD\nA --> B", &Theme::amoled(), 1.0).expect("png");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn text_is_drawn_in_the_theme_color_with_the_bundled_font() {
    let theme = Theme::amoled();
    let image = render_image("flowchart LR\nA[Text]", &theme, 3.0).expect("obrázek");
    // Něco v barvě písma (zelená) a nic jiného než zelená a průhlednost.
    let px = image.rgba.as_chunks::<4>().0;
    let strongest = px.iter().max_by_key(|p| p[3]).expect("pixely");
    assert!(
        strongest[1] > 100 && strongest[0] < 30 && strongest[2] < 30,
        "{strongest:?}"
    );
}

#[test]
fn special_characters_in_labels_do_not_break_the_svg() {
    let source = "flowchart TD\nA[\"a < b & \\\"c\\\" > d\"] --> B[ěščřžýáíé]";
    let image = render_image(source, &Theme::amoled(), 1.0).expect("obrázek");
    assert!(has_ink(&image));
}

#[test]
fn large_graphs_render_in_reasonable_time() {
    let mut source = String::from("flowchart TD\n");
    for i in 0..60 {
        source.push_str(&format!("N{i} --> N{}\nN{i} --> N{}\n", i + 1, i + 2));
    }
    let started = std::time::Instant::now();
    let d = render_svg(&source, &Theme::amoled()).expect("diagram");
    assert!(d.height > 500.0);
    assert!(
        started.elapsed().as_secs() < 20,
        "trvalo {:?}",
        started.elapsed()
    );
}

#[test]
fn every_diagram_kind_survives_garbage_input() {
    let theme = Theme::amoled();
    for header in [
        "flowchart TD",
        "sequenceDiagram",
        "classDiagram",
        "erDiagram",
        "C4Context",
        "architecture-beta",
        "stateDiagram-v2",
        "pie",
        "gantt",
        "timeline",
        "mindmap",
    ] {
        for garbage in [
            "",
            "-->",
            "{{{{",
            "A -->",
            "\"\"\"",
            "x:y:z",
            "[*] --> [*]",
            "end\nend",
            "}}}}",
        ] {
            let source = format!("{header}\n{garbage}\n");
            // Nesmí spadnout; chyba nebo prázdný diagram jsou v pořádku.
            let _ = render_svg(&source, &theme);
        }
    }
}

#[test]
fn oversized_and_deeply_nested_diagrams_are_rejected_not_hung() {
    let theme = Theme::amoled();
    let huge = format!("flowchart TD\n{}", "A --> B\n".repeat(3_000));
    assert!(matches!(
        render_svg(&huge, &theme),
        Err(MermaidError::Syntax(_))
    ));
    let mut nested = String::from("flowchart TD\n");
    for i in 0..40 {
        nested.push_str(&format!("subgraph s{i}\n"));
    }
    nested.push_str("A\n");
    nested.push_str(&"end\n".repeat(40));
    assert!(matches!(
        render_svg(&nested, &theme),
        Err(MermaidError::Syntax(_))
    ));
    let cyclic = "architecture-beta\ngroup a(cloud)[A] in b\ngroup b(cloud)[B] in a\nservice s(server)[S] in a";
    assert!(render_svg(cyclic, &theme).is_ok());
    let states = format!(
        "stateDiagram-v2\n{}A\n{}",
        "state X {\n".repeat(40),
        "}\n".repeat(40)
    );
    assert!(matches!(
        render_svg(&states, &theme),
        Err(MermaidError::Syntax(_))
    ));
}

#[test]
fn an_invalid_pattern_matches_nothing_instead_of_panicking() {
    let valid = Pattern::new(r"~([^~]*)~");
    assert_eq!(valid.replace_all("List~int~", "<$1>"), "List<int>");
    assert!(valid.captures("~a~").is_some());
    let invalid = Pattern::new("(");
    assert!(invalid.captures("(").is_none());
    assert_eq!(invalid.replace_all("(a)", "x"), "(a)");
}
