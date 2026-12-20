use super::*;

/// Úseky řádku jako `(text, druh, tučné, kurzíva)`.
fn spans(line: &str) -> Vec<(String, Class, bool, bool)> {
    spans_in(line, State::Normal, false).0
}

fn spans_in(line: &str, state: State, first: bool) -> (Vec<(String, Class, bool, bool)>, State) {
    let (segments, next) = highlight_line(line, state, first);
    let spans = segments
        .into_iter()
        .map(|s| {
            (
                line[s.range].to_owned(),
                s.style.class,
                s.style.bold,
                s.style.italic,
            )
        })
        .collect();
    (spans, next)
}

fn class_of(line: &str, text: &str) -> Option<Class> {
    spans(line)
        .into_iter()
        .find(|(t, ..)| t == text)
        .map(|(_, class, ..)| class)
}

#[test]
fn plain_text_has_no_segments() {
    assert!(spans("jen obyčejný text, čísla 123 a diakritika žluťoučký").is_empty());
}

#[test]
fn heading_marker_and_text() {
    let s = spans("## Nadpis *kurzíva*");
    assert_eq!(s[0], ("##".into(), Class::Marker, false, false));
    assert_eq!(s[1], (" Nadpis ".into(), Class::Heading, true, false));
    assert!(
        s.iter()
            .any(|(t, c, b, i)| t == "kurzíva" && *c == Class::Heading && *b && *i)
    );
    assert!(
        spans("#bez mezery")
            .iter()
            .all(|(_, c, ..)| *c == Class::Tag)
    );
    assert!(
        spans("####### sedm")
            .iter()
            .all(|(_, c, ..)| *c != Class::Heading)
    );
}

#[test]
fn bold_and_italic_with_markers() {
    let s = spans("a **tučně** b *kurzíva* c");
    assert_eq!(s[0], ("**".into(), Class::Marker, false, false));
    assert_eq!(s[1], ("tučně".into(), Class::Text, true, false));
    assert_eq!(s[2], ("**".into(), Class::Marker, false, false));
    assert!(s.contains(&("kurzíva".into(), Class::Text, false, true)));
    let nested = spans("***obojí***");
    assert!(
        nested.iter().any(|(t, _, b, i)| t == "obojí" && *b && *i),
        "{nested:?}"
    );
}

#[test]
fn underscores_inside_words_are_not_emphasis() {
    assert!(spans("snake_case_name").is_empty());
    assert!(spans("a * b * c").is_empty());
    assert!(!spans("_kurzíva_").is_empty());
}

#[test]
fn code_wikilinks_links_tags_highlight_strike_comment() {
    assert_eq!(
        class_of("a `kód **x**` b", "`kód **x**`"),
        Some(Class::Code)
    );
    assert_eq!(
        class_of("viz [[Poznámka#H|alias]] a", "[[Poznámka#H|alias]]"),
        Some(Class::Link)
    );
    assert_eq!(class_of("![[obr.png]]", "![[obr.png]]"), Some(Class::Link));
    assert!(
        spans("[text](https://x.cz)")
            .iter()
            .any(|(t, c, ..)| t == "[text" && *c == Class::Link)
    );
    assert_eq!(
        class_of("a #stav/hotovo b", "#stav/hotovo"),
        Some(Class::Tag)
    );
    assert_eq!(
        class_of("a ==vyznač== b", "==vyznač=="),
        Some(Class::Highlight)
    );
    assert_eq!(class_of("a ~~pryč~~ b", "~~pryč~~"), Some(Class::Strike));
    assert_eq!(
        class_of("a %%skryto%% b", "%%skryto%%"),
        Some(Class::Comment)
    );
    assert!(
        spans("číslo #123 a url https://x.cz/#kotva")
            .iter()
            .all(|(t, c, ..)| *c == Class::Link && t == "https://x.cz/#kotva")
    );
    assert!(spans("x#y").is_empty());
}

#[test]
fn lists_tasks_quotes_and_rules() {
    let s = spans("  - [ ] úkol");
    assert_eq!(s[0], ("-".into(), Class::Marker, false, false));
    assert_eq!(s[1], ("[ ]".into(), Class::Marker, false, false));
    assert_eq!(spans("12. a")[0].0, "12.");
    assert_eq!(
        spans("> citace **t**")[0],
        (">".into(), Class::Marker, false, false)
    );
    assert!(
        spans("> citace")
            .iter()
            .any(|(t, c, ..)| t == "citace" && *c == Class::Quote)
    );
    assert!(
        spans("> [!note] Titulek")
            .iter()
            .any(|(t, c, ..)| t == "[!note]" && *c == Class::Highlight)
    );
    assert_eq!(spans("---")[0].1, Class::Marker);
    assert!(spans("-bez mezery").is_empty());
    let table = spans("| a | **b** |");
    assert_eq!(
        table
            .iter()
            .filter(|(t, c, ..)| t == "|" && *c == Class::Marker)
            .count(),
        3
    );
}

#[test]
fn escapes_and_prices_are_left_alone() {
    assert!(
        spans(r"\*ne kurzíva\*")
            .iter()
            .all(|(t, c, ..)| t == "\\" && *c == Class::Marker)
    );
    assert_eq!(hidden(r"\*ne kurzíva\*"), vec!["\\", "\\"]);
    assert!(spans("Cena 5 $ a 10 $").is_empty());
    assert_eq!(
        class_of("vzorec $E=mc^2$ tady", "$E=mc^2$"),
        Some(Class::Code)
    );
}

#[test]
fn block_ids_are_markers() {
    assert_eq!(class_of("odstavec ^blok-1", "^blok-1"), Some(Class::Marker));
    assert!(spans("a^b").is_empty());
}

#[test]
fn frontmatter_is_tracked_across_lines() {
    let (s, state) = spans_in("---", State::Normal, true);
    assert_eq!(state, State::Frontmatter);
    assert_eq!(s[0].1, Class::Marker);
    let (s, state) = spans_in("tags: [a, b]", state, false);
    assert_eq!(state, State::Frontmatter);
    assert_eq!(s[0], ("tags:".into(), Class::Marker, false, false));
    let (_, state) = spans_in("---", state, false);
    assert_eq!(state, State::Normal);
    // `---` mimo první řádek je vodorovná čára, ne frontmatter.
    assert_eq!(spans_in("---", State::Normal, false).1, State::Normal);
}

#[test]
fn fenced_code_blocks_open_and_close_by_matching_fence() {
    let (_, state) = spans_in("```text", State::Normal, false);
    assert_eq!(state, State::Fence('`', 3, None));
    let (s, state) = spans_in("let x = **1**;", state, false);
    assert_eq!(s, [("let x = **1**;".into(), Class::Code, false, false)]);
    assert_eq!(state, State::Fence('`', 3, None));
    assert_eq!(
        spans_in("~~~", state.clone(), false).1,
        State::Fence('`', 3, None)
    );
    assert_eq!(spans_in("```", state, false).1, State::Normal);
    // Delší ohrada se zavře jen stejně dlouhou nebo delší.
    let (_, state) = spans_in("````", State::Normal, false);
    assert_eq!(spans_in("```", state.clone(), false).1, state);
    assert_eq!(spans_in("````", state, false).1, State::Normal);
    // Odsazení čtyř mezer není ohrada.
    assert_eq!(spans_in("    ```", State::Normal, false).1, State::Normal);
}

#[test]
fn code_blocks_with_a_known_language_get_token_colors() {
    let (marks, state) = analyze_line("```rust title=\"a.rs\"", State::Normal, false);
    assert_eq!(marks.block, Some(LineBlock::FenceOpen));
    assert_eq!(marks.code_language.as_deref(), Some("rust"));
    assert!(matches!(state, State::Fence('`', 3, Some(_))));

    let (marks, state) = analyze_line("let x = 1; // hotovo", state, false);
    assert_eq!(marks.block, Some(LineBlock::Code));
    assert_eq!(marks.code_language, None);
    let classes: Vec<(&str, Class)> = marks
        .segments
        .iter()
        .map(|s| {
            (
                "let x = 1; // hotovo".get(s.range.clone()).unwrap_or(""),
                s.style.class,
            )
        })
        .collect();
    assert!(
        classes.contains(&("let", Class::Token(Token::Keyword))),
        "{classes:?}"
    );
    assert!(
        classes.contains(&("1", Class::Token(Token::Number))),
        "{classes:?}"
    );
    assert!(
        classes.contains(&("// hotovo", Class::Token(Token::Comment))),
        "{classes:?}"
    );
    // Obyčejný text bloku se zvýrazněným jazykem nemá barvu kódu.
    assert!(classes.iter().all(|(_, class)| *class != Class::Code));

    let (marks, state) = analyze_line("```", state, false);
    assert_eq!(marks.block, Some(LineBlock::FenceClose));
    assert_eq!(state, State::Normal);
}

#[test]
fn code_blocks_without_a_known_language_keep_the_code_color() {
    let (_, state) = analyze_line("```mermaid", State::Normal, false);
    let (marks, _) = analyze_line("graph TD", state, false);
    assert_eq!(marks.segments.len(), 1);
    assert_eq!(marks.segments[0].style.class, Class::Code);
}

#[test]
fn highlighter_recomputes_a_code_block_after_an_edit_inside_it() {
    let mut lines = ["```js", "/* a", "b */ let c;", "let d;", "```"];
    let mut highlighter = Highlighter::default();
    highlighter.reset(lines.len());
    let mut marks = vec![LineMarks::default(); lines.len()];
    highlighter.update(0, lines.len(), |i| lines[i].to_owned(), |i, m| marks[i] = m);
    let comment = |marks: &LineMarks| {
        marks
            .segments
            .iter()
            .any(|s| s.style.class == Class::Token(Token::Comment))
    };
    assert!(comment(&marks[2]));
    // Po zavření komentáře na řádku 1 už řádek 2 komentář není a přepočítá se i dál.
    lines[1] = "/* a */";
    highlighter.splice(1, 1, 1);
    highlighter.update(1, 1, |i| lines[i].to_owned(), |i, m| marks[i] = m);
    assert!(comment(&marks[1]));
    assert!(!comment(&marks[2]));
}

#[test]
fn math_block_is_marked_as_a_fenced_block_of_language_math() {
    let (open, state) = analyze_line("$$", State::Normal, false);
    assert_eq!(open.block, Some(LineBlock::FenceOpen));
    assert_eq!(open.code_language.as_deref(), Some(MATH_LANGUAGE));
    let (body, state) = analyze_line("\\frac{a}{b}", state, false);
    assert_eq!(body.block, Some(LineBlock::Code));
    let (close, state) = analyze_line("$$", state, false);
    assert_eq!(close.block, Some(LineBlock::FenceClose));
    assert_eq!(state, State::Normal);
}

#[test]
fn inline_math_is_collected_but_prices_and_code_are_not() {
    let (marks, _) = analyze_line("a $x^2$ b, cena 5 $ a 10 $ a `$y$`", State::Normal, false);
    assert_eq!(marks.math.len(), 1);
    assert_eq!(marks.math[0].range, 2..7);
    assert_eq!(marks.math[0].latex, "x^2");
}

#[test]
fn math_blocks_and_multiline_comments() {
    let (_, state) = spans_in("$$", State::Normal, false);
    assert_eq!(state, State::Math);
    assert_eq!(
        spans_in("\\int x", state.clone(), false).0[0].1,
        Class::Code
    );
    assert_eq!(spans_in("$$", state, false).1, State::Normal);

    let (s, state) = spans_in("text %% začátek", State::Normal, false);
    assert_eq!(state, State::Comment);
    assert!(
        s.iter()
            .any(|(t, c, ..)| t == "%% začátek" && *c == Class::Comment)
    );
    let (s, state) = spans_in("uvnitř", state, false);
    assert_eq!(s[0].1, Class::Comment);
    assert_eq!(state, State::Comment);
    let (s, state) = spans_in("konec %% a **tučně**", state, false);
    assert_eq!(state, State::Normal);
    assert_eq!(s[0], ("konec %%".into(), Class::Comment, false, false));
    assert!(s.iter().any(|(t, _, b, _)| t == "tučně" && *b));
}

#[test]
fn comment_markers_inside_inline_code_do_not_open_a_comment() {
    assert_eq!(spans_in("`%%` text", State::Normal, false).1, State::Normal);
}

#[test]
fn non_ascii_text_never_splits_a_character() {
    for line in [
        "**žluťoučký** `kůň` [[úvod]] #čeština ==ďábel== *ó* ~~ž~~",
        "ů*ů*ů",
        "[ž](ž)",
    ] {
        let (segments, _) = highlight_line(line, State::Normal, false);
        for s in segments {
            assert!(
                line.is_char_boundary(s.range.start) && line.is_char_boundary(s.range.end),
                "{line}"
            );
        }
    }
}

fn run(text: &str) -> (Vec<String>, Highlighter) {
    let lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let mut h = Highlighter::default();
    h.reset(lines.len());
    h.update(0, lines.len(), |i| lines[i].clone(), |_, _| {});
    (lines, h)
}

#[test]
fn incremental_update_stops_when_the_state_stops_changing() {
    let (mut lines, mut h) = run("a\n```\nkód\n```\nb\nc\nd");
    // Vložení řádku `x` před blok: přepočtou se oba nové řádky a pak ještě jeden, který potvrdí,
    // že stav uvnitř bloku se nezměnil. Zbytek dokumentu se nepřepočítává.
    lines.insert(1, "x".into());
    h.splice(1, 1, 2);
    let done = h.update(1, 2, |i| lines[i].clone(), |_, _| {});
    assert_eq!(done, 3);

    // Smazání úvodní ohrady převrátí stav všech dalších řádků.
    lines[2] = "bez ohrady".into();
    let done = h.update(2, 1, |i| lines[i].clone(), |_, _| {});
    assert!(done > 1, "{done}");
    // Stav odpovídá úplnému přepočtu od začátku.
    let (_, fresh) = run(&lines.join("\n"));
    assert_eq!(h.ends, fresh.ends);
}

#[test]
fn replacing_a_line_keeps_the_information_that_its_state_changed() {
    let (mut lines, mut h) = run("---\na: 1\n---\ntext");
    // Z první řádky přestane být frontmatter: stav všech dalších řádků se musí přepočítat,
    // i když nový řádek sám končí ve stavu Normal.
    lines[0] = "``---".into();
    h.splice(0, 1, 1);
    let done = h.update(0, 1, |i| lines[i].clone(), |_, _| {});
    assert_eq!(done, 3);
    let (_, fresh) = run(&lines.join("\n"));
    assert_eq!(h.ends, fresh.ends);
}

#[test]
fn incremental_update_matches_a_full_recompute_after_random_edits() {
    let mut text: Vec<String> = [
        "---", "a: 1", "---", "```", "x", "```", "%% c", "d", "%%", "$$", "e", "$$", "k",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let mut h = Highlighter::default();
    h.reset(text.len());
    h.update(0, text.len(), |i| text[i].clone(), |_, _| {});
    let replacements = ["```", "%%", "$$", "---", "text", "", "~~~"];
    for step in 0..60 {
        let line = (step * 7) % text.len();
        text[line] = replacements[(step * 3) % replacements.len()].to_owned();
        h.update(line, 1, |i| text[i].clone(), |_, _| {});
        let mut fresh = Highlighter::default();
        fresh.reset(text.len());
        fresh.update(0, text.len(), |i| text[i].clone(), |_, _| {});
        assert_eq!(h.ends, fresh.ends, "krok {step}");
    }
}

/// Skrývané úseky řádku jako text.
fn hidden(line: &str) -> Vec<String> {
    let (marks, _) = analyze_line(line, State::Normal, false);
    marks
        .hidden
        .into_iter()
        .map(|range| line[range].to_owned())
        .collect()
}

#[test]
fn heading_hides_hashes_and_the_space_and_reports_the_level() {
    assert_eq!(hidden("## Nadpis"), ["## "]);
    let (marks, _) = analyze_line("### Nadpis", State::Normal, false);
    assert_eq!(marks.heading, Some(3));
    let (marks, _) = analyze_line("text", State::Normal, false);
    assert_eq!(marks.heading, None);
    assert!(hidden("#bez mezery").is_empty());
}

#[test]
fn emphasis_highlight_strike_and_code_hide_their_markers() {
    assert_eq!(hidden("a **tučné** b"), ["**", "**"]);
    assert_eq!(hidden("*kurzíva* a _taky_"), ["*", "*", "_", "_"]);
    assert_eq!(hidden("***obojí***"), ["***", "***"]);
    assert_eq!(hidden("==zvýraznění=="), ["==", "=="]);
    assert_eq!(hidden("~~pryč~~"), ["~~", "~~"]);
    assert_eq!(hidden("`kód` a ``dva ` tiky``"), ["`", "`", "``", "``"]);
}

#[test]
fn links_show_only_their_text() {
    assert_eq!(hidden("[text](soubor.md)"), ["[", "](soubor.md)"]);
    assert_eq!(hidden("[[Poznámka]]"), ["[[", "]]"]);
    assert_eq!(hidden("[[Poznámka|alias]]"), ["[[Poznámka|", "]]"]);
    // Embed a obrázek mají vlastní vykreslení, jejich zdroj se neschovává po částech.
    assert!(hidden("![[obr.png]]").is_empty());
    assert!(hidden("![alt](obr.png)").is_empty());
}

#[test]
fn nested_markers_inside_a_link_are_hidden_too() {
    // Sousední značky splynou do jednoho úseku.
    assert_eq!(hidden("[**tučný** odkaz](a.md)"), ["[**", "**", "](a.md)"]);
}

#[test]
fn plain_text_escapes_and_prices_hide_nothing() {
    assert!(hidden("obyčejný text").is_empty());
    assert!(hidden("cena 5 * 3 = 15").is_empty());
    assert!(hidden("snake_case_slovo").is_empty());
}

#[test]
fn tasks_hide_the_bullet_and_report_the_box() {
    let line = "  - [x] hotovo";
    let (marks, _) = analyze_line(line, State::Normal, false);
    let task = marks.task.expect("zaškrtávátko");
    assert!(task.checked());
    assert_eq!(&line[task.range], "[x]");
    assert_eq!(hidden(line), ["- "]);

    let (marks, _) = analyze_line("1. [ ] čeká", State::Normal, false);
    assert!(!marks.task.expect("zaškrtávátko").checked());
    assert_eq!(hidden("1. [ ] čeká"), ["1. "]);
    // Obyčejná odrážka a hranaté závorky mimo seznam úkol nejsou.
    assert!(
        analyze_line("- text", State::Normal, false)
            .0
            .task
            .is_none()
    );
    assert!(hidden("- text").is_empty());
    assert!(
        analyze_line("[ ] bez odrážky", State::Normal, false)
            .0
            .task
            .is_none()
    );
}

fn class_at(line: &str, text: &str) -> Option<Class> {
    let (marks, _) = analyze_line(line, State::Normal, false);
    let at = line.find(text)?;
    let classes: Vec<Class> = marks
        .segments
        .iter()
        .filter(|s| s.range.start <= at && at + text.len() <= s.range.end)
        .map(|s| s.style.class)
        .collect();
    classes.last().copied()
}

#[test]
fn custom_task_statuses_get_a_box() {
    for (line, status) in [
        ("- [/] dělám", '/'),
        ("- [-] zrušeno", '-'),
        ("- [?] otázka", '?'),
    ] {
        let (marks, _) = analyze_line(line, State::Normal, false);
        let task = marks.task.expect("zaškrtávátko");
        assert_eq!(task.status, status);
        assert_eq!(line[task.range.clone()], format!("[{status}]"));
    }
    let line = "- [ž] vlastní";
    let task = analyze_line(line, State::Normal, false)
        .0
        .task
        .expect("úkol");
    assert_eq!(&line[task.range], "[ž]");
    assert!(
        analyze_line("- [] nic", State::Normal, false)
            .0
            .task
            .is_none()
    );
    assert!(
        analyze_line("- [ab] dva", State::Normal, false)
            .0
            .task
            .is_none()
    );
}

#[test]
fn task_metadata_is_muted_and_closed_tasks_struck() {
    let line = "- [ ] Úkol ⏫ 🔁 every week 📅 2026-11-01 a dál `📅 kód`";
    assert_eq!(class_at(line, "📅 2026-11-01"), Some(Class::TaskMeta));
    assert_eq!(class_at(line, "🔁 every week"), Some(Class::TaskMeta));
    assert_eq!(class_at(line, "⏫"), Some(Class::TaskMeta));
    assert_eq!(class_at(line, "a dál"), None);
    assert_eq!(class_at(line, "Úkol"), None);
    assert_eq!(class_at(line, "📅 kód"), Some(Class::Code));
    let done = "- [x] Hotovo ✅ 2026-11-01";
    assert_eq!(class_at(done, "Hotovo"), Some(Class::Strike));
    // Mimo úkol se emoji neobarvují.
    assert_eq!(class_at("- text 📅 2026-11-01", "📅"), None);
}

fn image(line: &str) -> Option<(String, Option<u32>, Option<u32>)> {
    analyze_line(line, State::Normal, false)
        .0
        .image
        .map(|image| (image.target, image.width, image.height))
}

#[test]
fn a_line_with_just_an_image_is_recognized_in_both_syntaxes() {
    assert_eq!(image("![[obr.png]]"), Some(("obr.png".into(), None, None)));
    // SVG kreslí editor přes `samar_render::svg`.
    assert_eq!(
        image("![Logo](Přílohy/samar.svg)"),
        Some(("Přílohy/samar.svg".into(), None, None))
    );
    assert_eq!(
        image("![[samar.svg|64]]"),
        Some(("samar.svg".into(), Some(64), None))
    );
    assert_eq!(
        image("  ![[Přílohy/foto.JPG|300]]  "),
        Some(("Přílohy/foto.JPG".into(), Some(300), None))
    );
    assert_eq!(
        image("![[a.webp|300x200]]"),
        Some(("a.webp".into(), Some(300), Some(200)))
    );
    assert_eq!(
        image("![alt](obr.png)"),
        Some(("obr.png".into(), None, None))
    );
    assert_eq!(
        image("![alt|120](moje%20foto.gif)"),
        Some(("moje foto.gif".into(), Some(120), None))
    );
    assert_eq!(
        image("![](<s mezerou.bmp> )"),
        Some(("s mezerou.bmp".into(), None, None))
    );
    assert_eq!(
        image("![x](a.png \"titulek\")"),
        Some(("a.png".into(), None, None))
    );
    // Adresa na internetu (stáhne ji aplikace se svolením), i bez přípony.
    assert_eq!(
        image("![x|200](https://example.com/a.png)"),
        Some(("https://example.com/a.png".into(), Some(200), None))
    );
    assert_eq!(
        image("![](https://example.com/obrazek?id=1)"),
        Some(("https://example.com/obrazek?id=1".into(), None, None))
    );
}

#[test]
fn other_lines_are_not_image_widgets() {
    assert_eq!(image("![[poznámka]]"), None);
    assert_eq!(image("![[plán.pdf]]"), None);
    assert_eq!(image("![x](ftp://example.com/a.png)"), None);
    assert_eq!(image("text ![[a.png]] a dál"), None);
    assert_eq!(image("![[a.png]] ![[b.png]]"), None);
    assert_eq!(image("[[a.png]]"), None);
    // V bloku kódu je to jen text.
    assert!(
        analyze_line("![[a.png]]", State::Fence('`', 3, None), false)
            .0
            .image
            .is_none()
    );
}

fn block(line: &str, state: State, first: bool) -> (Option<LineBlock>, State) {
    let (marks, next) = analyze_line(line, state, first);
    (marks.block, next)
}

#[test]
fn rules_fences_and_frontmatter_tag_their_lines() {
    assert_eq!(
        block("---", State::Normal, false),
        (Some(LineBlock::Rule), State::Normal)
    );
    assert_eq!(
        block("---", State::Normal, true),
        (Some(LineBlock::FrontmatterStart), State::Frontmatter)
    );
    assert_eq!(
        block("a: 1", State::Frontmatter, false),
        (Some(LineBlock::Frontmatter), State::Frontmatter)
    );
    assert_eq!(
        block("---", State::Frontmatter, false),
        (Some(LineBlock::FrontmatterEnd), State::Normal)
    );
    assert_eq!(
        block("```text", State::Normal, false),
        (Some(LineBlock::FenceOpen), State::Fence('`', 3, None))
    );
    assert_eq!(
        block("kód", State::Fence('`', 3, None), false),
        (Some(LineBlock::Code), State::Fence('`', 3, None))
    );
    assert_eq!(
        block("```", State::Fence('`', 3, None), false),
        (Some(LineBlock::FenceClose), State::Normal)
    );
    assert_eq!(block("text", State::Normal, false).0, None);
}

#[test]
fn callouts_carry_kind_title_fold_and_continue_over_quoted_lines() {
    let (header, state) = block("> [!Warning]- Pozor  ", State::Normal, false);
    assert_eq!(
        header,
        Some(LineBlock::CalloutHeader {
            kind: "warning".into(),
            title: "Pozor".into(),
            fold: Fold::Closed,
        })
    );
    assert_eq!(state, State::Callout);
    let (header, _) = block("> [!tip]+", State::Normal, false);
    assert_eq!(
        header,
        Some(LineBlock::CalloutHeader {
            kind: "tip".into(),
            title: String::new(),
            fold: Fold::Open,
        })
    );
    let (body, state) = block("> obsah", State::Callout, false);
    assert_eq!(
        (body, state),
        (Some(LineBlock::CalloutBody), State::Callout)
    );
    // Callout končí prvním řádkem bez `>`.
    assert_eq!(
        block("jiný text", State::Callout, false),
        (None, State::Normal)
    );
    // Vnořený callout je jen citace, nezačíná vlastní blok.
    assert_eq!(
        block("> > [!note] x", State::Normal, false),
        (None, State::Normal)
    );
    // Obyčejná citace blokem není.
    assert_eq!(
        block("> citace", State::Normal, false),
        (None, State::Normal)
    );
}

#[test]
fn the_quote_marker_of_a_callout_body_is_hidden() {
    let (marks, _) = analyze_line("> obsah **tučně**", State::Callout, false);
    let hidden: Vec<_> = marks
        .hidden
        .iter()
        .map(|r| &"> obsah **tučně**"[r.clone()])
        .collect();
    assert_eq!(hidden, [">", "**", "**"]);
}

fn marks(line: &str) -> LineMarks {
    analyze_line(line, State::Normal, false).0
}

fn text_of<'a>(line: &'a str, range: &Range<usize>) -> &'a str {
    &line[range.clone()]
}

#[test]
fn equals_highlight_has_a_default_fill_and_hides_its_markers() {
    let line = "Běžné ==zvýraznění== v textu";
    let marks = marks(line);
    assert_eq!(marks.fills.len(), 1);
    assert_eq!(text_of(line, &marks.fills[0].range), "zvýraznění");
    assert_eq!(marks.fills[0].color, None);
    assert_eq!(marks.hidden.len(), 2);
}

#[test]
fn mark_tag_fills_with_its_background_and_hides_the_tags() {
    let line = r#"a <mark style="background: #BBFABBA6;">zelená</mark> b"#;
    let marks = marks(line);
    assert_eq!(marks.fills.len(), 1);
    assert_eq!(text_of(line, &marks.fills[0].range), "zelená");
    assert_eq!(marks.fills[0].color, Some([0xbb, 0xfa, 0xbb, 0xa6]));
    assert_eq!(marks.hidden.len(), 2);
    assert!(marks.tints.is_empty());
}

#[test]
fn span_and_font_tint_the_text() {
    let line =
        r##"<span style="color: #f9e2af">žlutý</span> a <font color="#f38ba8">růžový</font>"##;
    let marks = marks(line);
    assert_eq!(marks.tints.len(), 2);
    assert_eq!(text_of(line, &marks.tints[0].range), "žlutý");
    assert_eq!(marks.tints[0].color, [0xf9, 0xe2, 0xaf, 255]);
    assert_eq!(text_of(line, &marks.tints[1].range), "růžový");
    assert_eq!(marks.tints[1].color, [0xf3, 0x8b, 0xa8, 255]);
    assert!(marks.fills.is_empty());
}

#[test]
fn html_without_color_or_closing_tag_is_plain_text() {
    assert!(marks("<mark>bez barvy</mark>").fills.is_empty());
    assert!(
        marks(r#"<mark style="background: #fff">nezavřené"#)
            .fills
            .is_empty()
    );
    assert!(
        marks(r#"<span style="font-weight: bold">tučné</span>"#)
            .tints
            .is_empty()
    );
    assert!(marks("a < b a c > d").fills.is_empty());
}

#[test]
fn colors_parse_from_hex_functions_and_names() {
    assert_eq!(parse_color("#fff"), Some([255, 255, 255, 255]));
    assert_eq!(parse_color(" #00AA00 "), Some([0, 170, 0, 255]));
    assert_eq!(parse_color("#00aa0080"), Some([0, 170, 0, 128]));
    assert_eq!(parse_color("rgb(1, 2, 3)"), Some([1, 2, 3, 255]));
    assert_eq!(parse_color("rgba(1,2,3,0.5)"), Some([1, 2, 3, 128]));
    assert_eq!(parse_color("Red"), Some([255, 0, 0, 255]));
    assert_eq!(parse_color("#12"), None);
    assert_eq!(parse_color("#ggg"), None);
    assert_eq!(parse_color("neexistuje"), None);
}

#[test]
fn tags_are_reported_with_their_names() {
    let line = "Tagy #projekt, #stav/hotovo a #123 nebo URL a#ne";
    let tags = marks(line).tags;
    let names: Vec<_> = tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["projekt", "stav/hotovo"]);
    assert_eq!(text_of(line, &tags[1].range), "#stav/hotovo");
}

#[test]
fn footnote_reference_definition_and_inline() {
    let line = "Tvrzení[^1] a další[^dlouha] i ^[inline poznámka].";
    let notes = marks(line).footnotes;
    assert_eq!(notes.len(), 3);
    assert_eq!(notes[0].kind, FootnoteKind::Reference);
    assert_eq!(notes[0].id, "1");
    assert_eq!(text_of(line, &notes[0].range), "[^1]");
    assert_eq!(notes[1].id, "dlouha");
    assert_eq!(notes[2].kind, FootnoteKind::Inline);
    assert_eq!(text_of(line, &notes[2].range), "^[inline poznámka]");

    let definition = "[^1]: Krátká poznámka.";
    let notes = marks(definition).footnotes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].kind, FootnoteKind::Definition);
    assert_eq!(notes[0].id, "1");
    assert_eq!(text_of(definition, &notes[0].range), "[^1]:");
}

#[test]
fn footnote_markers_are_hidden_but_the_id_stays() {
    let line = "a[^1]b";
    let marks = marks(line);
    let hidden: Vec<_> = marks.hidden.iter().map(|r| text_of(line, r)).collect();
    assert_eq!(hidden, ["[^", "]"]);
}

#[test]
fn malformed_footnotes_are_plain_text() {
    assert!(marks("a [^ b] c").footnotes.is_empty());
    assert!(marks("a [^nezavřená").footnotes.is_empty());
    assert!(marks("a ^[] b").footnotes.is_empty());
}

#[test]
fn comment_lines_are_marked_for_reading() {
    assert!(marks("%%celý řádek%%").comment_line);
    assert!(marks("  %%celý řádek%%  ").comment_line);
    assert!(!marks("Text %%komentář%% dál").comment_line);
    assert!(!marks("Obyčejný řádek").comment_line);
    // Víceřádkový komentář: úvodní řádek, vnitřek i prázdný řádek uvnitř.
    let (open, state) = analyze_line("%%", State::Normal, false);
    assert!(open.comment_line);
    assert_eq!(state, State::Comment);
    let (inside, state) = analyze_line("skrytý blok", state, false);
    assert!(inside.comment_line);
    let (blank, state) = analyze_line("", state, false);
    assert!(blank.comment_line);
    let (close, state) = analyze_line("%%", state, false);
    assert!(close.comment_line);
    assert_eq!(state, State::Normal);
}

#[test]
fn text_after_a_closing_comment_is_not_a_comment_line() {
    let (close, _) = analyze_line("konec %% a text", State::Comment, false);
    assert!(!close.comment_line);
}

#[test]
fn nested_highlight_inside_html_mark_keeps_both_fills() {
    let line = r#"<mark style="background: #ff0000">a ==b== c</mark>"#;
    assert_eq!(marks(line).fills.len(), 2);
}

#[test]
fn table_rows_mark_pipes_and_delimiters() {
    let (marks, _) = analyze_line("| a | [[x\\|y]] |", State::Normal, false);
    let row = marks.table.expect("řádek tabulky");
    assert_eq!(row.pipes, vec![0, 4, 15]);
    assert!(
        marks
            .segments
            .iter()
            .any(|s| s.range == (0..1) && s.style.class == Class::Marker)
    );
    let (marks, _) = analyze_line("|---|:-:|", State::Normal, false);
    assert!(marks.table.expect("oddělovač").is_delimiter());
    assert!(
        marks
            .segments
            .iter()
            .all(|s| s.style.class == Class::Marker)
    );
    // V kódu ani v nadpisu tabulka není.
    let (marks, _) = analyze_line("| a |", State::Fence('`', 3, None), false);
    assert_eq!(marks.table, None);
    let (marks, _) = analyze_line("# a | b", State::Normal, false);
    assert_eq!(marks.table, None);
    let (marks, _) = analyze_line("<!-- TBLFM: $2=$1 -->", State::Normal, false);
    assert!(marks.table_formula);
}

/// Zvýrazní všechno najednou, jako referenci pro líné počítání.
fn all_at_once(lines: &[String]) -> Vec<LineMarks> {
    let mut h = Highlighter::default();
    h.reset(lines.len());
    let mut out = vec![LineMarks::default(); lines.len()];
    h.update(0, usize::MAX, |i| lines[i].clone(), |i, m| out[i] = m);
    out
}

fn long_note() -> Vec<String> {
    let mut lines = Vec::new();
    for block in 0..40 {
        lines.push(format!("# Nadpis {block}"));
        lines.push("text s **tučným** a [[odkazem]]".to_owned());
        lines.push("```rust".to_owned());
        lines.push("let x = 1; // kód".to_owned());
        lines.push("```".to_owned());
        lines.push("- [ ] úkol".to_owned());
    }
    lines
}

#[test]
fn lazy_open_computes_a_window_and_steps_finish_the_rest() {
    let lines = long_note();
    let expected = all_at_once(&lines);
    let mut h = Highlighter::default();
    h.reset(lines.len());
    let mut got = vec![LineMarks::default(); lines.len()];
    let first = h.update_lazy(0, 50, |i| lines[i].clone(), |i, m| got[i] = m);
    assert_eq!(first, 50);
    assert!(h.is_pending());
    let mut rounds = 0;
    while h.is_pending() {
        let done = h.step(40, |i| lines[i].clone(), |i, m| got[i] = m);
        assert!(done > 0 && done <= 40);
        rounds += 1;
    }
    assert!(rounds > 1);
    assert_eq!(got, expected);
    assert_eq!(h.step(40, |i| lines[i].clone(), |_, _| {}), 0);
}

#[test]
fn an_edit_during_lazy_open_waits_for_the_steps_and_ends_up_correct() {
    let mut lines = long_note();
    let mut h = Highlighter::default();
    h.reset(lines.len());
    let mut got = vec![LineMarks::default(); lines.len()];
    h.update_lazy(0, 50, |i| lines[i].clone(), |i, m| got[i] = m);
    // Odstraněná úvodní ohrada kódu změní stav všech řádků za ní.
    lines[2] = "obyčejný řádek".to_owned();
    h.splice(2, 1, 1);
    h.update_lazy(2, 1, |i| lines[i].clone(), |i, m| got[i] = m);
    assert!(h.is_pending());
    while h.is_pending() {
        h.step(33, |i| lines[i].clone(), |i, m| got[i] = m);
    }
    assert_eq!(got, all_at_once(&lines));
}

#[test]
fn a_step_that_stops_midway_invalidates_the_next_computed_line() {
    let lines = long_note();
    let mut h = Highlighter::default();
    h.reset(lines.len());
    let mut got = vec![LineMarks::default(); lines.len()];
    h.update(0, usize::MAX, |i| lines[i].clone(), |i, m| got[i] = m);
    let mut edited = lines.clone();
    edited[2] = "obyčejný řádek".to_owned();
    h.splice(2, 1, 1);
    // Přepočet jen krátké dávky nesmí nechat za sebou zastaralý stav.
    h.step(3, |i| edited[i].clone(), |i, m| got[i] = m);
    while h.is_pending() {
        h.step(7, |i| edited[i].clone(), |i, m| got[i] = m);
    }
    assert_eq!(got, all_at_once(&edited));
}

/// Rozbor celého textu přes `Highlighter` (s pohledem na další řádek kvůli Setext).
fn analyze_all(text: &str) -> Vec<LineMarks> {
    let lines: Vec<&str> = text.lines().collect();
    let mut highlighter = Highlighter::default();
    highlighter.reset(lines.len());
    let mut out: Vec<Option<LineMarks>> = vec![None; lines.len()];
    highlighter.update(
        0,
        usize::MAX,
        |i| lines[i].to_owned(),
        |i, marks| out[i] = Some(marks),
    );
    out.into_iter().map(|m| m.expect("každý řádek")).collect()
}

#[test]
fn bullets_are_marked_but_task_bullets_are_not() {
    let line = "- položka";
    assert_eq!(marks(line).bullet, Some(0..1));
    assert_eq!(marks("  * hvězdička").bullet, Some(2..3));
    assert_eq!(marks("+ plus").bullet, Some(0..1));
    assert_eq!(marks("1. číslo").bullet, None);
    assert_eq!(marks("- [ ] úkol").bullet, None);
}

#[test]
fn plain_quotes_hide_markers_and_keep_depth() {
    let m = marks("> > vnořená");
    assert_eq!(m.quote, 2);
    assert_eq!(hidden("> > vnořená"), vec![">", ">"]);
    assert_eq!(marks("> [!note] T").quote, 0);
    assert_eq!(marks("text").quote, 0);
}

#[test]
fn setext_headings_use_the_next_line() {
    let all = analyze_all("Nadpis\n===\n\nDruhý\n---\n\n- seznam\n---\n");
    assert_eq!(all[0].heading, Some(1));
    assert_eq!(all[1].hidden, vec![0..3]);
    assert!(all[1].setext_underline);
    assert_eq!(all[3].heading, Some(2));
    assert_eq!(all[4].hidden, vec![0..3]);
    // Pod položkou seznamu je `---` čára, ne nadpis.
    assert_eq!(all[6].heading, None);
    assert_eq!(all[7].block, Some(LineBlock::Rule));
}

#[test]
fn setext_heading_follows_an_edit_of_the_underline() {
    let mut lines = ["Nadpis".to_owned(), "text".to_owned()];
    let mut highlighter = Highlighter::default();
    highlighter.reset(2);
    let mut out: Vec<Option<LineMarks>> = vec![None; 2];
    highlighter.update(0, usize::MAX, |i| lines[i].clone(), |i, m| out[i] = Some(m));
    assert_eq!(out[0].as_ref().and_then(|m| m.heading), None);
    lines[1] = "===".to_owned();
    highlighter.update(1, 1, |i| lines[i].clone(), |i, m| out[i] = Some(m));
    assert_eq!(out[0].as_ref().and_then(|m| m.heading), Some(1));
}

#[test]
fn indented_code_needs_a_blank_line_and_not_a_list() {
    let all = analyze_all("text\n    ne kód\n\n    kód\n\tkód2\n\n- položka\n\n    pokračování\n");
    assert!(!all[1].indented_code);
    assert!(all[3].indented_code);
    assert!(all[4].indented_code);
    assert!(!all[8].indented_code);
    let first = analyze_all("    kód na začátku\n");
    assert!(first[0].indented_code);
}

#[test]
fn autolinks_and_bare_urls() {
    assert_eq!(
        class_of("viz <https://example.org> tu", "https://example.org"),
        Some(Class::Link)
    );
    assert_eq!(hidden("viz <https://example.org> tu"), vec!["<", ">"]);
    assert_eq!(
        class_of("<user@user.abc>", "user@user.abc"),
        Some(Class::Link)
    );
    assert_eq!(
        class_of("jdi na www.example.org.", "www.example.org"),
        Some(Class::Link)
    );
    assert_eq!(
        class_of("(viz https://a.cz/x)", "https://a.cz/x"),
        Some(Class::Link)
    );
    assert_eq!(
        class_of(
            "https://cs.wikipedia.org/wiki/Rust_(jazyk) ok",
            "https://cs.wikipedia.org/wiki/Rust_(jazyk)"
        ),
        Some(Class::Link)
    );
    assert!(spans("a <b> c").is_empty());
}

#[test]
fn reference_links_and_definitions() {
    let line = "viz [dokumentace][doc] a [tohle][]";
    assert_eq!(class_of(line, "[dokumentace"), Some(Class::Link));
    assert_eq!(hidden(line), vec!["[", "][doc]", "[", "][]"]);
    let def = "[doc]: https://example.org \"Titulek\"";
    assert_eq!(class_of(def, "[doc]:"), Some(Class::Marker));
    assert_eq!(class_of(def, "https://example.org"), Some(Class::Link));
    assert!(!marks(def).paragraph);
    assert!(
        marks("[^1]: poznámka")
            .footnotes
            .iter()
            .any(|f| f.id == "1")
    );
}

#[test]
fn link_destinations_with_parentheses() {
    let line = "[Rust](https://cs.wikipedia.org/wiki/Rust_(jazyk)) dál";
    assert_eq!(
        hidden(line),
        vec!["[", "](https://cs.wikipedia.org/wiki/Rust_(jazyk))"]
    );
    let angle = "[a](<moje poznámka.md>) b";
    assert_eq!(hidden(angle), vec!["[", "](<moje poznámka.md>)"]);
}

#[test]
fn simple_html_formatting_tags() {
    let line = "a <b>tučně</b> <em>kurzívou</em> <kbd>Ctrl</kbd> <s>pryč</s><br>";
    let s = spans(line);
    assert!(s.iter().any(|(t, _, bold, _)| t == "tučně" && *bold));
    assert!(s.iter().any(|(t, _, _, italic)| t == "kurzívou" && *italic));
    assert_eq!(class_of(line, "Ctrl"), Some(Class::Code));
    assert_eq!(class_of(line, "pryč"), Some(Class::Strike));
    assert_eq!(
        hidden(line),
        vec![
            "<b>", "</b>", "<em>", "</em>", "<kbd>", "</kbd>", "<s>", "</s>"
        ]
    );
    assert!(spans("<div>blok</div>").is_empty());
}

#[test]
fn live_preview_fixture_renders_new_constructs() {
    let text = include_str!("../../../../fixtures/vault/Live Preview.md");
    let lines: Vec<&str> = text.lines().collect();
    let all = analyze_all(text);
    let at = |needle: &str| {
        lines
            .iter()
            .position(|line| line.starts_with(needle))
            .expect("řádek je v ukázce")
    };
    assert!(all[at("- Odrážka")].bullet.is_some());
    assert_eq!(all[at("> > Vnořená")].quote, 2);
    assert_eq!(all[at("Setext nadpis první")].heading, Some(1));
    assert_eq!(all[at("Setext nadpis druhé")].heading, Some(2));
    assert!(all[at("    fn odsazeny")].indented_code);
    assert!(!all[at("[docs]:")].paragraph);
    assert!(!all[at("Escapované")].hidden.is_empty());
}

#[test]
fn templater_commands_look_like_code_and_dataview_blocks_carry_a_note() {
    assert_eq!(
        class_of(
            "Dnes <% tp.date.now(\"YYYY-MM-DD\") %> hotovo",
            "<% tp.date.now(\"YYYY-MM-DD\") %>"
        ),
        Some(Class::Code)
    );
    // Bez uzavírací `%>` to není příkaz Templateru.
    assert_ne!(class_of("a <% b", "<% b"), Some(Class::Code));
    assert_eq!(
        foreign_block_note("dataview"),
        Some("dotaz Dataview, výsledek s modulem Deklarativní bloky")
    );
    assert!(foreign_block_note("DataviewJS").is_some());
    assert_eq!(foreign_block_note("rust"), None);
}

#[test]
fn colors_inside_html_tags_are_not_tags() {
    let line = "<div style=\"border: 1px solid #00aa00\">text #tag</div>";
    let names: Vec<String> = marks(line).tags.into_iter().map(|t| t.name).collect();
    assert_eq!(names, vec!["tag".to_owned()]);
    // Automatický odkaz značka HTML není.
    assert!(!is_html_tag("<https://example.com>"));
    assert!(is_html_tag("</div>"));
}

#[test]
fn images_inside_a_line_are_collected_but_whole_line_images_are_not() {
    let line =
        "Logo ![Logo](Přílohy/logo.png) a ![[ukazka.png|64]], ne ![[Poznámka]] ani [a](b.png)";
    let (marks, _) = analyze_line(line, State::Normal, false);
    let found: Vec<(&str, &str, Option<u32>)> = marks
        .images
        .iter()
        .map(|span| {
            (
                &line[span.range.clone()],
                span.embed.target.as_str(),
                span.embed.width,
            )
        })
        .collect();
    assert_eq!(
        found,
        vec![
            ("![Logo](Přílohy/logo.png)", "Přílohy/logo.png", None),
            ("![[ukazka.png|64]]", "ukazka.png", Some(64)),
        ]
    );
    let (whole, _) = analyze_line("![[ukazka.png]]", State::Normal, false);
    assert!(whole.image.is_some());
    assert!(whole.images.is_empty());
    let (code, _) = analyze_line("a `![[ukazka.png]]` b", State::Normal, false);
    assert!(code.images.is_empty());
}

#[test]
fn images_in_table_cells_are_collected() {
    let line = r"| Logo | ![[samar.svg\|32]] | ![a](Přílohy/ukazka.png) |";
    let (marks, _) = analyze_line(line, State::Normal, false);
    assert!(marks.table.is_some());
    let found: Vec<(&str, Option<u32>)> = marks
        .images
        .iter()
        .map(|span| (span.embed.target.as_str(), span.embed.width))
        .collect();
    assert_eq!(
        found,
        vec![("samar.svg", Some(32)), ("Přílohy/ukazka.png", None)]
    );
}
