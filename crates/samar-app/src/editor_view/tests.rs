use std::time::Instant;

use iced::advanced::mouse::click;
use iced::{Font, Point, Rectangle, Size};

use super::state::{Decor, Motion};
use samar_core::EditorMode;

use super::{Action, EditorState, TaskSettings};

fn state(text: &str) -> EditorState {
    let mut state = EditorState::new(text, Font::MONOSPACE, 14.0);
    state.apply(Action::Resize(Size::new(400.0, 200.0)));
    state
}

fn type_text(state: &mut EditorState, text: &str) {
    for c in text.chars() {
        state.apply(Action::Insert(c.to_string()));
    }
}

fn click_at(state: &mut EditorState, x: f32, y: f32) {
    state.apply(Action::Click {
        point: Point::new(x, y),
        kind: click::Kind::Single,
        extend: false,
    });
}

#[test]
fn types_czech_text_and_undoes_it() {
    let mut state = state("");
    type_text(&mut state, "Příliš žluťoučký kůň");
    assert_eq!(state.editor().text(), "Příliš žluťoučký kůň");
    state.apply(Action::Insert("\n".into()));
    type_text(&mut state, "úpěl ďábelské ódy");
    assert_eq!(state.editor().cursor().line, 1);

    // Slova, mezery a nový řádek jsou samostatné kroky: ódy, mezera, ďábelské, mezera, úpěl, Enter.
    for _ in 0..6 {
        state.apply(Action::Undo);
    }
    assert_eq!(state.editor().text(), "Příliš žluťoučký kůň");
    state.apply(Action::Redo);
    assert_eq!(state.editor().text(), "Příliš žluťoučký kůň\n");
}

#[test]
fn cursor_rect_follows_typing_and_lines() {
    let mut state = state("");
    let start = state.cursor_rect().expect("kurzor na prázdném dokumentu");
    type_text(&mut state, "abc");
    let after = state.cursor_rect().expect("kurzor po psaní");
    assert!(after.x > start.x);
    state.apply(Action::Insert("\n".into()));
    let next_line = state.cursor_rect().expect("kurzor na dalším řádku");
    assert!(next_line.y > after.y);
    assert_eq!(next_line.x, start.x);
}

#[test]
fn click_places_cursor_and_drag_selects() {
    let mut state = state("hello world\nsecond line");
    click_at(&mut state, 0.0, 3.0);
    assert_eq!(state.editor().selection().head, 0);

    // Daleko vpravo na prvním řádku = konec řádku, pod textem = konec dokumentu.
    click_at(&mut state, 390.0, 3.0);
    assert_eq!(state.editor().selection().head, 11);
    click_at(&mut state, 5.0, 190.0);
    assert_eq!(state.editor().selection().head, 23);

    click_at(&mut state, 0.0, 3.0);
    state.apply(Action::Drag(Point::new(390.0, 3.0)));
    assert_eq!(state.selected_text().as_deref(), Some("hello world"));
    assert!(!state.selection_rects().is_empty());
}

#[test]
fn double_and_triple_click_select_word_and_line() {
    let mut state = state("foo bar\nbaz");
    state.apply(Action::Click {
        point: Point::new(0.0, 3.0),
        kind: click::Kind::Double,
        extend: false,
    });
    assert_eq!(state.selected_text().as_deref(), Some("foo"));
    state.apply(Action::Click {
        point: Point::new(0.0, 3.0),
        kind: click::Kind::Triple,
        extend: false,
    });
    assert_eq!(state.selected_text().as_deref(), Some("foo bar\n"));
}

#[test]
fn shift_click_extends_selection() {
    let mut state = state("hello world");
    click_at(&mut state, 0.0, 3.0);
    state.apply(Action::Click {
        point: Point::new(390.0, 3.0),
        kind: click::Kind::Single,
        extend: true,
    });
    assert_eq!(state.selected_text().as_deref(), Some("hello world"));
}

#[test]
fn long_lines_wrap_and_vertical_motion_follows_visual_lines() {
    let text = "slovo ".repeat(40);
    let mut state = state(&text);
    state.apply(Action::Move(Motion::DocStart, false));
    let first = state.cursor_rect().expect("kurzor");

    state.apply(Action::Move(Motion::Down, false));
    let second = state.cursor_rect().expect("kurzor po posunu dolů");
    // Pořád první logický řádek, ale jiný vizuální řádek.
    assert_eq!(state.editor().cursor().line, 0);
    assert!(second.y > first.y);
    assert!(state.editor().selection().head > 0);

    state.apply(Action::Move(Motion::Up, false));
    assert_eq!(state.editor().selection().head, 0);
    // Na prvním vizuálním řádku už Up neudělá nic nového.
    state.apply(Action::Move(Motion::Up, false));
    assert_eq!(state.editor().selection().head, 0);
}

#[test]
fn without_wrapping_long_lines_scroll_horizontally_and_keep_the_cursor_visible() {
    let text = format!("{}\nkrátký", "slovo ".repeat(40));
    let mut state = state(&text);
    state.set_wrap(false);
    assert!(!state.wraps());
    assert_eq!(state.horizontal_scroll(), 0.0);
    let (start, size) = state
        .horizontal_scrollbar()
        .expect("dlouhý řádek se nevejde, má být vodorovný posuvník");
    assert_eq!(start, 0.0);
    assert!(size < 1.0, "{size}");

    // Řádek se nezalomil: Down jde na další logický řádek, ne na druhý vizuální.
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 1);

    // Konec dlouhého řádku: obsah se posune tak, aby byl kurzor vidět.
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::LineEnd, false));
    let cursor = state.cursor_rect().expect("kurzor");
    let shift = state.horizontal_scroll();
    assert!(cursor.x > 400.0, "{cursor:?}");
    assert!(shift > 0.0);
    assert!(
        cursor.x - shift <= 400.0,
        "kurzor mimo: {cursor:?}, posun {shift}"
    );

    // Kolečko doleva až na začátek, doprava nejvýš ke konci nejdelšího řádku.
    state.apply(Action::ScrollHorizontal(-100_000.0));
    assert_eq!(state.horizontal_scroll(), 0.0);
    state.apply(Action::ScrollHorizontal(100_000.0));
    let max = state.horizontal_scroll();
    assert!(max > 0.0 && max <= cursor.x, "{max} vs {cursor:?}");

    // Klik v posunutém obsahu (widget přičte posun) trefí znak daleko v řádku.
    state.apply(Action::ScrollHorizontal(-100_000.0));
    state.apply(Action::ScrollHorizontal(300.0));
    let shift = state.horizontal_scroll();
    click_at(&mut state, shift + 5.0, 3.0);
    assert_eq!(state.editor().cursor().line, 0);
    assert!(
        state.editor().cursor().column > 20,
        "{:?}",
        state.editor().cursor()
    );

    // Zpět se zalamováním: žádný vodorovný posun a řádek má zase víc vizuálních řádků.
    state.set_wrap(true);
    assert_eq!(state.horizontal_scroll(), 0.0);
    assert!(state.horizontal_scrollbar().is_none());
    state.apply(Action::ScrollHorizontal(50.0));
    assert_eq!(state.horizontal_scroll(), 0.0);
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 0);
}

#[test]
fn wide_tables_and_code_scroll_sideways_on_their_own_while_text_wraps() {
    let long = "slovo".repeat(20);
    let text = format!(
        "{}\n| A | B |\n| --- | --- |\n| {long} | x |\n\n```\n{long}\n```\nkonec",
        "text ".repeat(30)
    );
    let mut state = live(&text);
    assert!(state.wraps());
    // Běžný text se zalamuje, řádky tabulky a kódu ne.
    assert!(state.visual_rows(0) > 1);
    assert_eq!(state.visual_rows(3), 1);
    assert_eq!(state.visual_rows(6), 1);
    // Široká tabulka se i tak zarovná a nakreslí mřížku.
    assert!(table_lines(&state) > 0);

    let bands = state.scroll_bands();
    assert_eq!(bands.len(), 2, "{bands:?}");
    let (table, code) = (bands[0], bands[1]);
    assert_eq!(table.key, 1);
    assert_eq!(code.key, 6);
    assert!(table.width > 400.0 && code.width > 400.0, "{bands:?}");
    assert_eq!(table.shift, 0.0);

    // Kolečko nad tabulkou posune jen tabulku, nejvýš ke konci nejdelšího řádku.
    let y = (table.top + table.bottom) / 2.0;
    state.apply(Action::ScrollBlock { y, pixels: 100.0 });
    let bands = state.scroll_bands();
    assert_eq!(bands[0].shift, 100.0);
    assert_eq!(bands[1].shift, 0.0);
    assert_eq!(state.band_shift_at(y), 100.0);
    state.apply(Action::ScrollBlock { y, pixels: 1.0e6 });
    let max = state.scroll_bands()[0].shift;
    assert!(max > 100.0 && max < table.width, "{max}");
    state.apply(Action::ScrollBlock { y, pixels: -1.0e6 });
    assert_eq!(state.scroll_bands()[0].shift, 0.0);

    // Obdélník v posunutém pásu se posune a ořízne, mimo pás zůstane.
    state.apply(Action::ScrollBlock { y, pixels: 50.0 });
    let bands = state.scroll_bands();
    let inside = Rectangle::new(Point::new(80.0, table.top), Size::new(20.0, 10.0));
    assert_eq!(
        state.place(&bands, inside),
        Some(Rectangle::new(
            Point::new(30.0, table.top),
            Size::new(20.0, 10.0)
        ))
    );
    let hidden = Rectangle::new(Point::new(10.0, table.top), Size::new(20.0, 10.0));
    assert_eq!(state.place(&bands, hidden), None);
    let above = Rectangle::new(Point::new(80.0, 0.0), Size::new(20.0, 10.0));
    assert_eq!(state.place(&bands, above), Some(above));

    // Konec dlouhého řádku kódu: pás kódu se posune, aby byl kurzor vidět.
    let code_end = text.find("\n```\nkonec").expect("konec kódu");
    state.select_range(text[..code_end].chars().count()..text[..code_end].chars().count());
    state.apply(Action::Move(Motion::LineEnd, false));
    let code = state.scroll_bands()[1];
    let cursor = state.cursor_rect().expect("kurzor");
    assert!(code.shift > 0.0, "{code:?}");
    assert!(cursor.x - code.shift <= 400.0, "{cursor:?} {code:?}");

    // Bez zalamování se pásy nepoužijí, posouvá se celý editor.
    state.set_wrap(false);
    assert!(state.scroll_bands().is_empty());
    state.set_wrap(true);
    assert_eq!(state.visual_rows(3), 1);
    assert!(state.visual_rows(0) > 1);
}

#[test]
fn wrapping_setting_survives_loading_another_note() {
    let mut state = state("a");
    state.set_wrap(false);
    state.load_text(&"slovo ".repeat(40));
    assert!(!state.wraps());
    assert!(state.horizontal_scrollbar().is_some());
}

#[test]
fn vertical_motion_keeps_horizontal_position_over_short_line() {
    let mut state = state("dlouhý řádek\nkrátký\ndlouhý řádek");
    click_at(&mut state, 100.0, 3.0);
    let column = state.editor().cursor().column;
    assert!(
        column > 7,
        "klik by měl skončit daleko za krátkým řádkem: {column}"
    );
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 1);
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 2);
    assert_eq!(state.editor().cursor().column, column);
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(
        state.editor().selection().head,
        state.editor().buffer().len_chars()
    );
}

#[test]
fn shift_down_selects_across_lines() {
    let mut state = state("aaa\nbbb\nccc");
    click_at(&mut state, 0.0, 3.0);
    state.apply(Action::Move(Motion::Down, true));
    state.apply(Action::Move(Motion::Down, true));
    assert_eq!(state.selected_text().as_deref(), Some("aaa\nbbb\n"));
}

fn numbered(lines: usize) -> String {
    (0..lines).map(|i| format!("řádek {i}\n")).collect()
}

#[test]
fn scrolling_moves_the_view_and_typing_brings_the_cursor_back() {
    let mut state = state(&numbered(1000));
    state.apply(Action::Move(Motion::DocStart, false));
    assert!(state.cursor_rect().is_some());

    state.apply(Action::Scroll(2000.0));
    assert!(
        state.cursor_rect().is_none(),
        "kurzor má být mimo obrazovku"
    );

    type_text(&mut state, "x");
    let rect = state.cursor_rect().expect("psaní vrátí kurzor do výřezu");
    assert!(rect.y >= 0.0 && rect.y < 200.0);
}

#[test]
fn resizing_does_not_pull_an_off_screen_cursor_back_into_view() {
    let mut state = state(&numbered(1000));
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Scroll(2000.0));
    let scrolled = state.scrollbar();
    // Překryvné okno skryje lištu a editor se zvětší: pohled zůstane, kde byl (UX-44).
    state.apply(Action::Resize(Size::new(400.0, 240.0)));
    assert!(
        state.cursor_rect().is_none(),
        "pohled nesmí skočit ke kurzoru"
    );
    assert_eq!(
        scrolled.map(|(start, _)| (start * 1000.0).round()),
        state.scrollbar().map(|(start, _)| (start * 1000.0).round())
    );
    // Viditelný kurzor po zmenšení okna vidět zůstane.
    state.apply(Action::Move(Motion::DocEnd, false));
    state.apply(Action::Resize(Size::new(400.0, 120.0)));
    assert!(state.cursor_rect().is_some());
}

#[test]
fn scrolling_stops_at_the_end_of_the_document() {
    let mut state = state(&numbered(30));
    for _ in 0..50 {
        state.apply(Action::Scroll(500.0));
    }
    state.apply(Action::Move(Motion::DocEnd, false));
    let rect = state.cursor_rect().expect("kurzor na konci");
    // Poslední (prázdný) řádek leží dole ve výřezu, ne mimo něj.
    assert!(rect.y + rect.height <= 200.5, "{rect:?}");
}

#[test]
fn page_down_and_up_move_by_a_screen() {
    let mut state = state(&numbered(500));
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::PageDown, false));
    let line = state.editor().cursor().line;
    assert!((5..=14).contains(&line), "{line}");
    state.apply(Action::Move(Motion::PageUp, false));
    assert_eq!(state.editor().cursor().line, 0);
}

#[test]
fn page_down_on_the_last_screen_and_page_up_on_the_first_reach_the_ends() {
    let mut state = state(&numbered(500));
    state.apply(Action::Move(Motion::DocEnd, false));
    state.apply(Action::Move(Motion::Up, false));
    state.apply(Action::Move(Motion::Up, false));
    state.apply(Action::Move(Motion::PageDown, false));
    assert_eq!(
        state.editor().selection().head,
        state.editor().buffer().len_chars()
    );
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Move(Motion::PageUp, false));
    assert_eq!(state.editor().selection().head, 0);
}

#[test]
fn home_and_end_follow_the_visual_line_and_home_is_smart() {
    let long = format!("  {}", "slovo ".repeat(80));
    let mut state = state(&long);
    state.apply(Action::Resize(Size::new(300.0, 400.0)));
    // Konec prvního viditelného řádku, ne celého odstavce.
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::LineEnd, false));
    let end = state.editor().selection().head;
    assert!(end > 2 && end < long.chars().count() - 10, "{end}");
    // Na druhém viditelném řádku jde Home na jeho začátek.
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Move(Motion::LineStart, false));
    let second = state.editor().selection().head;
    assert!(second > end && second <= end + 3, "{second} {end}");
    // Na prvním řádku: první znak za odsazením, pak úplný začátek a zase zpět.
    state.apply(Action::Move(Motion::Up, false));
    state.apply(Action::Move(Motion::LineStart, false));
    assert_eq!(state.editor().selection().head, 2);
    state.apply(Action::Move(Motion::LineStart, false));
    assert_eq!(state.editor().selection().head, 0);
    state.apply(Action::Move(Motion::LineStart, false));
    assert_eq!(state.editor().selection().head, 2);
    // Shift+End rozšíří výběr.
    state.apply(Action::Move(Motion::LineEnd, true));
    assert_eq!(state.editor().selection().anchor, 2);
}

#[test]
fn editing_in_the_middle_keeps_layout_in_sync_with_the_model() {
    let mut state = state(&numbered(50));
    click_at(&mut state, 0.0, 3.0);
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Insert("\n\nnový\n".into()));
    state.apply(Action::Move(Motion::WordRight, true));
    state.apply(Action::DeleteSelection);
    state.apply(Action::Undo);
    state.apply(Action::Undo);
    state.apply(Action::Redo);

    // Sazba musí mít přesně tolik řádků jako model.
    assert_eq!(
        state.layout_line_count(),
        state.editor().buffer().len_lines()
    );
    for i in [0, 1, 3, 10, 40] {
        assert_eq!(
            state.layout_line_text(i),
            state.editor().buffer().line_text(i)
        );
    }
}

#[test]
fn set_font_keeps_text_and_cursor() {
    let mut state = state("ahoj světe");
    state.apply(Action::Move(Motion::DocEnd, false));
    let before = state.cursor_rect().expect("kurzor");
    state.set_font(Font::MONOSPACE, 28.0);
    let after = state.cursor_rect().expect("kurzor po zvětšení");
    assert!(after.x > before.x);
    assert_eq!(state.editor().text(), "ahoj světe");
}

/// Měření latence psaní v dokumentu s 10 000 řádky (včetně přepočtu sazby).
/// Spuštění: `cargo test -p samar-app --release -- --ignored --nocapture typing_latency`.
#[test]
#[ignore = "měření, ne kontrola"]
fn typing_latency_in_10k_lines() {
    let text: String = (0..10_000)
        .map(|i| {
            format!("Řádek {i}: příliš žluťoučký kůň úpěl ďábelské ódy, **tučně** a [[odkaz]].\n")
        })
        .collect();
    let started = Instant::now();
    let mut state = colored(&text);
    println!("otevření: {:?}", started.elapsed());

    state.apply(Action::Click {
        point: Point::new(0.0, 3.0),
        kind: click::Kind::Single,
        extend: false,
    });
    state.apply(Action::Move(Motion::PageDown, false));
    for _ in 0..200 {
        state.apply(Action::Move(Motion::PageDown, false));
    }

    let keys = 500;
    let started = Instant::now();
    for i in 0..keys {
        state.apply(Action::Insert(["ž", "k", "ů", " "][i % 4].into()));
    }
    let per_key = started.elapsed() / keys as u32;
    println!(
        "psaní: {per_key:?} na znak, kurzor na řádku {}",
        state.editor().cursor().line
    );
    assert!(per_key.as_millis() < 8, "psaní je pomalé: {per_key:?}");
}

/// Editor ve zdrojovém režimu s rozlišitelnými barvami.
fn colored(text: &str) -> EditorState {
    let mut state = live(text);
    state.set_mode(EditorMode::Source);
    state
}

/// Barvy zvýraznění, které jdou v testech od sebe rozeznat.
fn test_colors() -> super::SyntaxColors {
    super::SyntaxColors {
        marker: iced::Color::from_rgb8(1, 1, 1),
        heading: iced::Color::from_rgb8(2, 2, 2),
        quote: iced::Color::from_rgb8(3, 3, 3),
        code: iced::Color::from_rgb8(4, 4, 4),
        link: iced::Color::from_rgb8(5, 5, 5),
        tag: iced::Color::from_rgb8(6, 6, 6),
        highlight: iced::Color::from_rgb8(7, 7, 7),
        comment: iced::Color::from_rgb8(8, 8, 8),
        strike: iced::Color::from_rgb8(9, 9, 9),
        frontmatter: iced::Color::from_rgb8(10, 10, 10),
        footnote: iced::Color::from_rgb8(11, 11, 11),
        task_meta: iced::Color::from_rgb8(12, 12, 12),
        tokens: super::TokenColors {
            keyword: iced::Color::from_rgb8(21, 21, 21),
            function: iced::Color::from_rgb8(22, 22, 22),
            type_: iced::Color::from_rgb8(23, 23, 23),
            constant: iced::Color::from_rgb8(24, 24, 24),
            number: iced::Color::from_rgb8(25, 25, 25),
            string: iced::Color::from_rgb8(26, 26, 26),
            comment: iced::Color::from_rgb8(27, 27, 27),
            operator: iced::Color::from_rgb8(28, 28, 28),
            property: iced::Color::from_rgb8(29, 29, 29),
            variable: iced::Color::from_rgb8(30, 30, 30),
        },
        background: iced::Color::BLACK,
        default_fill: iced::Color::from_rgba8(255, 243, 163, 0.65),
        colored_tags: false,
    }
}

/// Editor v Live Preview (výchozí režim) s rozlišitelnými barvami.
fn live(text: &str) -> EditorState {
    let mut state = state(text);
    state.set_syntax(Some(test_colors()));
    state
}

#[test]
fn markdown_is_colored_and_bold_and_plain_text_keeps_default() {
    let state = colored("# Nadpis\ntext **tučně**\n");
    assert_eq!(state.style_at(0, 0).0, Some((1, 1, 1)));
    assert_eq!(state.style_at(0, 3), (Some((2, 2, 2)), true));
    assert_eq!(state.style_at(1, 0), (None, false));
    assert_eq!(state.style_at(1, 8), (None, true));
}

#[test]
fn typing_a_fence_recolors_the_lines_below_and_removing_it_restores_them() {
    let mut state = colored("a\nb **x**\nc");
    assert_eq!(state.style_at(1, 4), (None, true));
    state.apply(Action::Click {
        point: Point::new(0.0, 0.0),
        kind: click::Kind::Single,
        extend: false,
    });
    type_text(&mut state, "```");
    state.apply(Action::Newline);
    // Pod otevřenou ohradou je všechno kód, tučné písmo zmizí.
    assert_eq!(state.style_at(2, 4), (Some((4, 4, 4)), false));
    assert_eq!(state.style_at(3, 0), (Some((4, 4, 4)), false));
    for _ in 0..4 {
        state.apply(Action::Backspace);
    }
    assert_eq!(state.style_at(1, 4), (None, true));
}

#[test]
fn incremental_coloring_equals_coloring_from_scratch_after_edits() {
    let mut state = colored("---\na: 1\n---\n```\nx\n```\n%% c\nd\n%%\ntext *i*");
    state.apply(Action::Click {
        point: Point::new(0.0, 0.0),
        kind: click::Kind::Single,
        extend: false,
    });
    for action in [
        Action::Type('`'),
        Action::Newline,
        Action::Move(Motion::Down, false),
        Action::Move(Motion::Down, false),
        Action::Insert("%%".into()),
        Action::Undo,
        Action::Delete,
        Action::Redo,
    ] {
        state.apply(action);
        let fresh = colored(&state.editor().text());
        for line in 0..state.layout_line_count() {
            let length = state.layout_line_text(line).len();
            for byte in 0..length {
                assert_eq!(
                    state.style_at(line, byte),
                    fresh.style_at(line, byte),
                    "{line}:{byte}"
                );
            }
        }
    }
}

#[test]
fn recoloring_after_replacing_the_whole_text_and_switching_it_off() {
    let mut state = colored("# a");
    state.replace_text("*b*\n> c");
    assert_eq!(state.style_at(0, 0).0, Some((1, 1, 1)));
    assert_eq!(state.style_at(1, 0).0, Some((1, 1, 1)));
    state.set_syntax(None);
    assert_eq!(state.style_at(0, 0).0, None);
}

#[test]
fn several_cursors_are_drawn_edited_together_and_collapse_on_demand() {
    let mut state = state("a\nb\nc");
    state.apply(Action::Click {
        point: Point::new(0.0, 3.0),
        kind: click::Kind::Single,
        extend: false,
    });
    assert_eq!(state.cursor_rects().len(), 1);
    state.apply(Action::AddCursorVertical(1));
    state.apply(Action::AddCursorVertical(1));
    assert_eq!(state.cursor_rects().len(), 3);
    state.apply(Action::Type('x'));
    assert_eq!(state.editor().text(), "xa\nxb\nxc");
    state.apply(Action::Newline);
    assert_eq!(state.editor().text(), "x\na\nx\nb\nx\nc");
    // Rozložení sazby odpovídá modelu i po úpravě na více místech.
    assert_eq!(
        state.layout_line_count(),
        state.editor().buffer().len_lines()
    );
    state.apply(Action::CollapseCursors);
    assert_eq!(state.cursor_rects().len(), 1);
}

#[test]
fn home_and_end_move_every_cursor() {
    let mut state = state("jedna\ndva\ntri");
    state.apply(Action::Move(Motion::DocEnd, false));
    state.apply(Action::AddCursorVertical(-1));
    state.apply(Action::AddCursorVertical(-1));
    state.apply(Action::Move(Motion::LineStart, false));
    state.apply(Action::Type('-'));
    assert_eq!(state.editor().text(), "-jedna\n-dva\n-tri");
    state.apply(Action::Move(Motion::LineEnd, false));
    state.apply(Action::Type('.'));
    assert_eq!(state.editor().text(), "-jedna.\n-dva.\n-tri.");
}

#[test]
fn ctrl_click_adds_a_cursor_and_select_next_adds_a_selection_rect() {
    let mut state = state("pes a pes");
    state.apply(Action::Click {
        point: Point::new(1.0, 3.0),
        kind: click::Kind::Single,
        extend: false,
    });
    state.apply(Action::AddCursor(Point::new(80.0, 3.0)));
    assert_eq!(state.cursor_rects().len(), 2);
    state.apply(Action::CollapseCursors);
    state.apply(Action::SelectNext);
    state.apply(Action::SelectNext);
    assert_eq!(state.selection_rects().len(), 2);
}

#[test]
fn a_suspended_editor_wakes_up_on_click() {
    let mut state = state("abc");
    state.set_suspended(true);
    assert!(state.is_suspended());
    click_at(&mut state, 1.0, 3.0);
    assert!(!state.is_suspended());
}

/// Šířka řádku sazby v bodech (součet šířek glyfů všech vizuálních řádků).
fn line_width(state: &EditorState, line: usize) -> f32 {
    state.layout_line_width(line)
}

#[test]
fn live_preview_hides_markers_away_from_the_cursor_and_shows_them_on_it() {
    let mut state = live("text\n**tučně** a *kurzíva*\n==zvýrazněno== a `kód`");
    let source = colored("text\n**tučně** a *kurzíva*\n==zvýrazněno== a `kód`");
    // Kurzor je na prvním řádku: ostatní jsou vykreslené, takže jsou užší než jejich zdroj.
    assert!(line_width(&state, 1) < line_width(&source, 1) - 3.0 * 5.0);
    assert!(line_width(&state, 2) < line_width(&source, 2) - 5.0);
    assert_eq!(line_width(&state, 0), line_width(&source, 0));

    // Kurzor na druhém řádku ukáže jeho zdroj a skryje zdroj prvního i třetího.
    let second_line = state.line_height() * 1.5;
    click_at(&mut state, 1.0, second_line);
    assert_eq!(state.editor().cursor().line, 1);
    assert_eq!(line_width(&state, 1), line_width(&source, 1));
    assert!(line_width(&state, 2) < line_width(&source, 2) - 5.0);
}

#[test]
fn source_mode_never_hides_anything() {
    let mut state = colored("a\n**b**\n# c");
    let source_width = line_width(&state, 1);
    state.apply(Action::Move(Motion::DocEnd, false));
    assert_eq!(line_width(&state, 1), source_width);
    state.set_mode(EditorMode::LivePreview);
    assert!(line_width(&state, 1) < source_width - 5.0);
    state.set_mode(EditorMode::Source);
    assert_eq!(line_width(&state, 1), source_width);
}

#[test]
fn live_preview_enlarges_headings_even_under_the_cursor() {
    let state = live("# Velký\ntext");
    let normal = state.line_height();
    assert!(state.layout_line_height(0) > normal * 1.4);
    assert_eq!(state.layout_line_height(1), normal);
    let source = colored("# Velký\ntext");
    assert_eq!(source.layout_line_height(0), normal);
}

#[test]
fn a_selection_over_several_lines_shows_all_of_their_source() {
    let mut state = live("a\n**b**\n**c**\n**d**");
    let hidden = line_width(&state, 2);
    let second_line = state.line_height() * 1.5;
    state.apply(Action::Click {
        point: Point::new(0.0, second_line),
        kind: click::Kind::Single,
        extend: false,
    });
    state.apply(Action::Move(Motion::Down, true));
    // Označené řádky 1 a 2 ukazují zdroj, řádek 3 zůstal vykreslený.
    assert!(line_width(&state, 2) > hidden + 5.0);
    assert!(line_width(&state, 3) < line_width(&state, 2));
}

#[test]
fn typing_a_marker_hides_it_once_the_cursor_leaves() {
    let mut state = live("x\ny");
    state.apply(Action::Move(Motion::DocEnd, false));
    type_text(&mut state, " **a**");
    let shown = line_width(&state, 1);
    state.apply(Action::Move(Motion::DocStart, false));
    assert!(line_width(&state, 1) < shown - 5.0);
    assert_eq!(state.editor().text(), "x\ny **a**");
}

#[test]
fn layout_matches_the_model_after_edits_in_live_preview() {
    let mut state = live("# a\n**b**\ntext");
    for action in [
        Action::Move(Motion::DocEnd, false),
        Action::Newline,
        Action::Type('*'),
        Action::Type('*'),
        Action::Insert("x".into()),
        Action::Move(Motion::Up, false),
        Action::Undo,
        Action::Redo,
    ] {
        state.apply(action);
        assert_eq!(
            state.layout_line_count(),
            state.editor().buffer().len_lines()
        );
    }
}

#[test]
fn a_folded_section_draws_no_task_boxes_of_its_hidden_lines() {
    let mut state = live("# Nadpis\n\ntext\n- [ ] úkol\n\n# Další\n- [ ] venku");
    state.set_tasks(no_dates());
    state.set_folding(true);
    assert_eq!(state.task_boxes().len(), 2);
    state.apply(Action::FoldAtCursor);
    assert!(state.layout_line_height(3) < 2.0);
    let boxes = state.task_boxes();
    assert_eq!(boxes.len(), 1, "zůstane jen úkol mimo sbalenou sekci");
    assert!(boxes[0].rect.y > state.line_height());
    state.apply(Action::ToggleFold(0));
    assert_eq!(state.task_boxes().len(), 2);
}

#[test]
fn task_boxes_are_drawn_on_rendered_lines_and_toggle_the_source() {
    let mut state = live("text\n- [ ] úkol\n- [x] hotovo");
    state.set_tasks(no_dates());
    let boxes = state.task_boxes();
    assert_eq!(boxes.len(), 2);
    assert!(!boxes[0].checked() && boxes[1].checked());
    assert_eq!(boxes[0].index, 7);
    // Zaškrtávátko leží nad řádkem, na kterém je.
    let line = state.line_height();
    assert!(boxes[0].rect.y >= line && boxes[0].rect.y < line * 2.0);

    state.apply(Action::ToggleTask(boxes[0].index));
    assert_eq!(state.editor().text(), "text\n- [x] úkol\n- [x] hotovo");
    // Kurzor zůstal na začátku dokumentu, klik ho nepřenesl na řádek úkolu.
    assert_eq!(state.editor().cursor().line, 0);
    state.apply(Action::ToggleTask(boxes[1].index));
    assert_eq!(state.editor().text(), "text\n- [x] úkol\n- [ ] hotovo");
    // Jedno undo vrátí jedno přepnutí.
    state.apply(Action::Undo);
    assert_eq!(state.editor().text(), "text\n- [x] úkol\n- [x] hotovo");
}

/// Úkoly bez doplňování data dokončení (testy nezávisí na dnešku).
fn no_dates() -> std::sync::Arc<TaskSettings> {
    std::sync::Arc::new(TaskSettings {
        done_date: false,
        cancelled_date: false,
        ..TaskSettings::default()
    })
}

#[test]
fn custom_statuses_cycle_and_blocked_tasks_are_marked() {
    let text =
        "- [/] dělám\n- [-] zrušeno\n- [?] otázka\n- [ ] A 🆔 a1\n- [ ] B ⛔ a1\n- [ ] C ⛔ zz";
    let mut state = live(text);
    let mut settings = TaskSettings {
        done_date: false,
        ..TaskSettings::default()
    };
    settings.open_ids.insert("a1".into());
    state.set_tasks(std::sync::Arc::new(settings));
    state.apply(Action::Move(Motion::DocEnd, false));
    state.apply(Action::Move(Motion::Down, false));
    let boxes = state.task_boxes();
    let kinds: Vec<_> = boxes
        .iter()
        .map(|b| (b.status, b.kind, b.blocked))
        .collect();
    use samar_md::StatusKind::{Cancelled, InProgress, Todo};
    assert_eq!(
        kinds[..5],
        [
            ('/', InProgress, false),
            ('-', Cancelled, false),
            ('?', Todo, false),
            (' ', Todo, false),
            (' ', Todo, true),
        ]
    );
    state.apply(Action::ToggleTask(boxes[0].index));
    state.apply(Action::ToggleTask(boxes[1].index));
    assert!(
        state
            .editor()
            .text()
            .starts_with("- [x] dělám\n- [ ] zrušeno\n")
    );
}

#[test]
fn toggling_a_task_does_not_scroll_to_the_cursor() {
    let text = format!("{}- [ ] dole\n", numbered(200));
    let mut state = live(&text);
    state.set_tasks(no_dates());
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Scroll(100_000.0));
    let task = *state.task_boxes().last().expect("úkol na konci je vidět");
    state.apply(Action::ToggleTask(task.index));
    assert!(state.editor().text().ends_with("- [x] dole\n"));
    assert!(state.cursor_rect().is_none(), "výřez zůstal dole");
    assert_eq!(state.task_boxes().last().map(|t| t.rect), Some(task.rect));
}

#[test]
fn completing_a_recurring_task_inserts_the_next_one_and_keeps_the_cursor() {
    let mut state = live("úvod\n- [ ] Zalít 🔁 every week 📅 2026-11-10\nkonec");
    let today = jiff::civil::Date::new(2026, 11, 11).expect("datum");
    // Kurzor na „konec“.
    state.apply(Action::Move(Motion::DocEnd, false));
    let index = state.task_boxes()[0].index;
    state.toggle_task(index, today);
    assert_eq!(
        state.editor().text(),
        "úvod\n- [ ] Zalít 🔁 every week 📅 2026-11-17\n\
         - [x] Zalít 🔁 every week 📅 2026-11-10 ✅ 2026-11-11\nkonec"
    );
    assert_eq!(state.editor().cursor().line, 3);
    state.apply(Action::Undo);
    assert_eq!(
        state.editor().text(),
        "úvod\n- [ ] Zalít 🔁 every week 📅 2026-11-10\nkonec"
    );
}

#[test]
fn the_task_under_the_cursor_shows_its_source_and_source_mode_has_no_boxes() {
    let mut state = live("- [ ] a\n- [ ] b");
    assert_eq!(state.task_boxes().len(), 1);
    state.apply(Action::Move(Motion::DocEnd, false));
    // Kurzor je na druhém úkolu: ten ukazuje zdroj, první se vykreslí.
    assert_eq!(state.task_boxes().len(), 1);
    assert_eq!(state.task_boxes()[0].index, 2);
    state.set_mode(EditorMode::Source);
    assert!(state.task_boxes().is_empty());
}

/// Editor s obrázkem `a.png` (`width`×`height`) uloženým v dočasné složce.
fn with_image(text: &str, width: u32, height: u32) -> (tempfile::TempDir, EditorState) {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::new(width, height)
        .save(dir.path().join("a.png"))
        .unwrap();
    let root = dir.path().to_path_buf();
    let mut state = live(text);
    state.set_images(Some(super::ImageLoader::new(move |target| {
        let path = root.join(target);
        path.is_file().then_some(path)
    })));
    (dir, state)
}

#[test]
fn an_image_line_reserves_its_height_and_is_drawn_until_the_cursor_enters_it() {
    let (_dir, mut state) = with_image("text\n![[a.png]]\nkonec", 120, 60);
    let normal = state.line_height();
    assert!(
        (state.layout_line_height(1) - 66.0).abs() < 0.5,
        "{}",
        state.layout_line_height(1)
    );
    let images = state.image_rects();
    assert_eq!(images.len(), 1);
    let (rect, loaded) = &images[0];
    assert_eq!((loaded.width, loaded.height), (120, 60));
    assert_eq!((rect.width, rect.height), (120.0, 60.0));
    assert_eq!(rect.y, normal);
    // Text pod obrázkem je odsunutý o výšku obrázku.
    assert!(state.layout_line_height(2) == normal);

    // Kurzor na řádku obrázku ukáže zdroj a obrázek zmizí.
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 1);
    assert!(state.image_rects().is_empty());
    assert_eq!(state.layout_line_height(1), normal);
}

fn inline_pictures(state: &EditorState) -> Vec<Rectangle> {
    state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Picture { rect, .. } => Some(rect),
            _ => None,
        })
        .collect()
}

#[test]
fn an_image_inside_a_line_is_drawn_over_its_hidden_source_until_the_cursor_enters_it() {
    let (_dir, mut state) = with_image(
        "úvod

Logo: ![Logo](a.png) a ![[a.png|20]] konec

konec",
        40,
        30,
    );
    let normal = state.line_height();
    let drawn = inline_pictures(&state);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert_eq!((drawn[0].width, drawn[0].height), (40.0, 30.0));
    assert_eq!((drawn[1].width, drawn[1].height), (20.0, 15.0));
    // Obrázky jsou za textem „Logo:“ a druhý vpravo od prvního.
    assert!(drawn[0].x > 10.0, "{drawn:?}");
    assert!(drawn[1].x >= drawn[0].x + drawn[0].width, "{drawn:?}");
    // Řádek je vysoký jako obrázek, aby nepřekryl sousední řádky.
    assert!(
        state.layout_line_height(2) >= 30.0,
        "{}",
        state.layout_line_height(2)
    );
    assert!(drawn[0].y >= 2.0 * normal - 0.5);

    // Kurzor na řádku ukáže zdroj a obrázky zmizí.
    state.apply(Action::GotoLine(2));
    assert!(inline_pictures(&state).is_empty());
    state.apply(Action::GotoLine(0));
    assert_eq!(inline_pictures(&state).len(), 2);
    // Ve zdroji se nekreslí.
    state.set_mode(EditorMode::Source);
    assert!(inline_pictures(&state).is_empty());
}

#[test]
fn a_missing_image_inside_a_line_stays_as_source() {
    let (_dir, state) = with_image(
        "úvod

text ![[chybi.png]] text
",
        40,
        30,
    );
    assert!(inline_pictures(&state).is_empty());
    assert_eq!(state.layout_line_height(2), state.line_height());
}

#[test]
fn wide_images_shrink_with_the_editor_width_and_missing_ones_stay_as_text() {
    let (_dir, mut state) = with_image("x\n![[a.png]]\n\n![[chybi.png]]\n![[a.png|50]]", 800, 400);
    state.apply(Action::Resize(Size::new(400.0, 600.0)));
    // Editor je 400 bodů široký: 800×400 se zmenší na 400×200.
    let first = state.image_rects()[0].0;
    assert_eq!((first.width, first.height), (400.0, 200.0));
    state.apply(Action::Resize(Size::new(200.0, 600.0)));
    let first = state.image_rects()[0].0;
    assert_eq!((first.width, first.height), (200.0, 100.0));
    // Chybějící soubor se vykreslí jako obyčejný řádek a požadovaná šířka platí.
    let rects = state.image_rects();
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[1].0.width, 50.0);
    assert_eq!(state.layout_line_height(3), state.line_height());
}

#[test]
fn source_mode_and_editors_without_a_loader_draw_no_images() {
    let (_dir, mut state) = with_image("x\n![[a.png]]", 10, 10);
    assert_eq!(state.image_rects().len(), 1);
    state.set_mode(EditorMode::Source);
    assert!(state.image_rects().is_empty());
    let plain = live("x\n![[a.png]]");
    assert!(plain.image_rects().is_empty());
}

fn labels(state: &EditorState) -> Vec<(String, Option<usize>)> {
    state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Label { text, fold, .. } => Some((text, fold)),
            _ => None,
        })
        .collect()
}

fn count(state: &EditorState, wanted: fn(&Decor) -> bool) -> usize {
    state.decorations().iter().filter(|d| wanted(d)).count()
}

fn is_rule(decor: &Decor) -> bool {
    matches!(decor, Decor::Rule(_))
}

fn is_panel(decor: &Decor) -> bool {
    matches!(decor, Decor::Panel(_))
}

fn is_bar(decor: &Decor) -> bool {
    matches!(decor, Decor::Bar(..))
}

#[test]
fn a_rule_is_drawn_as_a_line_until_the_cursor_enters_it() {
    // `---` hned pod odstavcem je nadpis Setext, proto `***`.
    let mut state = live("x\n***\ny");
    assert_eq!(count(&state, is_rule), 1);
    let rule = state
        .decorations()
        .into_iter()
        .find_map(|d| match d {
            Decor::Rule(rect) => Some(rect),
            _ => None,
        })
        .expect("čára");
    let line = state.line_height();
    assert!(rule.y > line && rule.y < line * 2.0, "{rule:?}");
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(count(&state, is_rule), 0);
}

#[test]
fn a_code_block_gets_a_frame_and_thin_fences_and_expands_as_a_whole() {
    let mut state = live("x\n```rust\nlet a = 1;\nlet b = 2;\n```\ny");
    assert_eq!(count(&state, is_panel), 1);
    // Úvodní ohrada nese jazyk a tlačítko, závěrečná je jen odsazení panelu, kód má běžnou výšku.
    assert!(state.layout_line_height(1) >= state.line_height());
    assert!(state.layout_line_height(4) < state.line_height() * 0.6);
    assert_eq!(state.layout_line_height(2), state.line_height());

    // Šipka dolů vstoupí na úvodní ohradu a kurzor v bloku ukáže celý jeho zdroj, včetně ohrad.
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 1);
    assert_eq!(count(&state, is_panel), 0);
    assert_eq!(state.layout_line_height(1), state.line_height());
    assert_eq!(state.layout_line_height(4), state.line_height());
}

#[test]
fn code_text_keeps_a_gap_from_the_frame_of_its_block() {
    let state = live("x\n```rust\nlet a = 1;\n```\ny\n\n    odsazený kód\n\nz");
    let panels: Vec<Rectangle> = state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Panel(rect) => Some(rect),
            _ => None,
        })
        .collect();
    assert_eq!(panels.len(), 2, "{panels:?}");
    // Text kódu začíná na x = 0, rámeček je o odstup vlevo a končí u pravého okraje (UX-15).
    for panel in panels {
        assert!(panel.x <= -super::state::CODE_TEXT_PAD + 1.0, "{panel:?}");
        assert!((panel.x + panel.width - (state.viewport().width - 0.5)).abs() < 0.01);
    }
}

fn copy_buttons(state: &EditorState) -> Vec<(String, usize, bool)> {
    state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Copy {
                text, line, done, ..
            } => Some((text, line, done)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_code_block_header_shows_the_language_and_a_copy_button() {
    let mut state = live("x\n```rust\nlet a = 1;\nlet b = 2;\n```\ny");
    assert_eq!(labels(&state), [("rust".to_owned(), None)]);
    assert_eq!(copy_buttons(&state), [("Kopírovat".to_owned(), 1, false)]);
    assert_eq!(
        state.code_text(1).as_deref(),
        Some("let a = 1;\nlet b = 2;")
    );
    // Jen úvodní ohrada je tlačítko; jiné řádky kód nevrací.
    assert_eq!(state.code_text(2), None);
    assert_eq!(state.code_text(0), None);

    // Po zkopírování tlačítko ukáže potvrzení, a to zmizí s další akcí.
    state.apply(Action::Copied(1));
    assert_eq!(copy_buttons(&state), [("Zkopírováno".to_owned(), 1, true)]);
    state.apply(Action::Hover(None));
    assert_eq!(copy_buttons(&state).len(), 1);
    assert!(copy_buttons(&state)[0].2);
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Move(Motion::DocEnd, false));
    assert_eq!(copy_buttons(&state), [("Kopírovat".to_owned(), 1, false)]);
}

#[test]
fn a_code_block_without_language_or_closing_fence_can_still_be_copied() {
    let state = live("x\n```\nahoj\nsvět");
    assert!(labels(&state).is_empty());
    assert_eq!(copy_buttons(&state).len(), 1);
    assert_eq!(state.code_text(1).as_deref(), Some("ahoj\nsvět"));
    let empty = live("x\n```\n```\ny");
    assert_eq!(empty.code_text(1).as_deref(), Some(""));
}

#[test]
fn code_in_a_known_language_is_colored_by_token() {
    let mut state = colored("```rust\nfn a() { let x = 1; } // hotovo\n```");
    state.apply(Action::Move(Motion::DocEnd, false));
    // `fn` je klíčové slovo, `1` číslo, komentář má vlastní barvu; mezera je obyčejný text.
    assert_eq!(state.style_at(1, 0).0, Some((21, 21, 21)));
    assert_eq!(state.style_at(1, 2).0, None);
    assert_eq!(state.style_at(1, 17).0, Some((25, 25, 25)));
    assert_eq!(state.style_at(1, 22).0, Some((27, 27, 27)));
}

#[test]
fn ctrl_k_inserts_a_code_block_and_wraps_a_selection() {
    let mut state = live("");
    state.apply(Action::CodeBlock);
    assert_eq!(state.editor().text(), "```\n\n```");
    assert_eq!(state.editor().cursor().line, 1);
    type_text(&mut state, "ls");
    assert_eq!(state.editor().text(), "```\nls\n```");

    let mut wrapped = live("a\nb");
    wrapped.select_range(0..3);
    wrapped.apply(Action::CodeBlock);
    assert_eq!(wrapped.editor().text(), "```\na\nb\n```");
    wrapped.apply(Action::Undo);
    assert_eq!(wrapped.editor().text(), "a\nb");
}

#[test]
fn ctrl_k_does_nothing_in_reading_mode() {
    let mut state = live("text");
    state.set_mode(EditorMode::Reading);
    state.apply(Action::CodeBlock);
    assert_eq!(state.editor().text(), "text");
}

#[test]
fn closed_frontmatter_collapses_to_a_summary_and_unclosed_stays_text() {
    let mut state = live("---\ntags: [a]\ncss: b\n---\ntext");
    // Kurzor je na prvním řádku, tedy ve frontmatteru: ukazuje zdroj.
    assert!(labels(&state).is_empty());
    state.apply(Action::Move(Motion::DocEnd, false));
    assert_eq!(labels(&state), [("Vlastnosti: tags, css".to_owned(), None)]);
    assert!(state.layout_line_height(1) < 2.0);
    assert!(state.layout_line_height(3) < 2.0);
    assert_eq!(state.layout_line_height(4), state.line_height());

    let mut open = live("---\na: 1\ntext");
    open.apply(Action::Move(Motion::DocEnd, false));
    assert!(labels(&open).is_empty());
    assert_eq!(open.layout_line_height(1), open.line_height());
}

#[test]
fn callouts_have_a_bar_a_title_and_fold_on_click() {
    let mut state = live("x\n> [!warning]- Pozor\n> tělo\n> další\ny");
    assert_eq!(count(&state, is_bar), 1);
    assert_eq!(labels(&state), [("► Pozor".to_owned(), Some(1))]);
    // Sbalený callout skryje tělo, hlavička je vyšší než běžný řádek.
    assert!(state.layout_line_height(2) < 2.0);
    assert!(state.layout_line_height(3) < 2.0);
    assert!(state.layout_line_height(1) > state.line_height());

    state.apply(Action::ToggleFold(1));
    assert_eq!(labels(&state), [("▼ Pozor".to_owned(), Some(1))]);
    assert_eq!(state.layout_line_height(2), state.line_height());
    state.apply(Action::ToggleFold(1));
    assert_eq!(labels(&state)[0].0, "► Pozor");
}

#[test]
fn callout_defaults_titles_and_non_foldable_ones() {
    let state = live("x\n> [!note]\n> text\n\n> [!tip]+ Rozbalený\n> text");
    assert_eq!(
        labels(&state),
        [
            ("Note".to_owned(), None),
            ("▼ Rozbalený".to_owned(), Some(4))
        ]
    );
    assert_eq!(count(&state, is_bar), 2);
}

#[test]
fn the_cursor_inside_a_callout_shows_its_whole_source_and_fold_state_follows_lines() {
    let mut state = live("x\n> [!warning]- Pozor\n> tělo\ny");
    state.apply(Action::ToggleFold(1));
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 2);
    assert!(labels(&state).is_empty());
    assert_eq!(count(&state, is_bar), 0);
    assert_eq!(state.layout_line_height(1), state.line_height());

    // Vložení řádku nahoře posune hlavičku a její stav sbalení jde s ní.
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Insert("nový\n".into()));
    assert_eq!(labels(&state), [("▼ Pozor".to_owned(), Some(2))]);
}

#[test]
fn blocks_do_nothing_in_source_mode() {
    let mut state = colored("x\n---\n```\nkód\n```\n> [!note]\n> t");
    assert!(state.decorations().is_empty());
    state.set_mode(EditorMode::LivePreview);
    assert!(!state.decorations().is_empty());
}

#[test]
fn switching_back_to_live_preview_collapses_multiline_blocks_completely() {
    let mut state = colored("---\ntags: [a]\ncss: b\n---\n\n> [!warning]- Pozor\n> tělo\n\nkonec");
    state.apply(Action::Move(Motion::DocEnd, false));
    state.set_mode(EditorMode::LivePreview);
    for line in [1, 2, 3] {
        assert!(
            state.layout_line_height(line) < 2.0,
            "frontmatter, řádek {line}"
        );
    }
    assert!(state.layout_line_height(6) < 2.0, "sbalené tělo calloutu");
}

#[test]
fn reading_mode_renders_every_line_even_under_the_cursor() {
    let text = "**tučně** a *kurzíva*\n***\n- [ ] úkol";
    let mut state = live(text);
    let source = colored(text);
    // Kurzor je na prvním řádku, který se v Live Preview ukáže jako zdroj; čára se kreslí.
    assert_eq!(line_width(&state, 0), line_width(&source, 0));
    let second_line = state.line_height() * 1.5;
    click_at(&mut state, 1.0, second_line);
    assert_eq!(state.editor().cursor().line, 1);
    assert_eq!(count(&state, is_rule), 0);
    state.set_mode(EditorMode::Reading);
    assert!(line_width(&state, 0) < line_width(&source, 0) - 3.0 * 5.0);
    assert_eq!(count(&state, is_rule), 1);
    assert_eq!(state.task_boxes().len(), 1);
    // Klik do vykresleného řádku ho nerozbalí.
    click_at(&mut state, 1.0, 1.0);
    assert!(line_width(&state, 0) < line_width(&source, 0) - 3.0 * 5.0);
}

#[test]
fn reading_mode_ignores_edits_but_allows_selecting_and_copying() {
    let mut state = live("první\ndruhý");
    state.set_mode(EditorMode::Reading);
    assert!(!state.is_editable());
    assert!(state.cursor_rects().is_empty());
    state.apply(Action::Insert("x".into()));
    state.apply(Action::Type('y'));
    state.apply(Action::Newline);
    state.apply(Action::Backspace);
    state.apply(Action::Delete);
    state.apply(Action::Undo);
    assert_eq!(state.editor().text(), "první\ndruhý");
    state.apply(Action::SelectAll);
    assert_eq!(state.selected_text().as_deref(), Some("první\ndruhý"));
    state.apply(Action::DeleteSelection);
    assert_eq!(state.editor().text(), "první\ndruhý");
    let search = samar_editor::Search::new("první", samar_editor::SearchOptions::default())
        .unwrap()
        .unwrap();
    assert_eq!(state.replace_all(&search, "x"), 0);
    assert_eq!(state.editor().text(), "první\ndruhý");

    state.set_mode(EditorMode::LivePreview);
    assert!(state.is_editable());
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Insert("x".into()));
    assert_eq!(state.editor().text(), "xprvní\ndruhý");
}

#[test]
fn reading_mode_still_toggles_tasks_and_callout_folds() {
    let mut state = live("- [ ] úkol\n\n> [!note]- Pozor\n> tělo");
    state.set_mode(EditorMode::Reading);
    state.set_tasks(no_dates());
    let task = state.task_boxes()[0];
    state.apply(Action::ToggleTask(task.index));
    assert_eq!(
        state.editor().text(),
        "- [x] úkol\n\n> [!note]- Pozor\n> tělo"
    );
    assert_eq!(labels(&state), [("► Pozor".to_owned(), Some(2))]);
    state.apply(Action::ToggleFold(2));
    assert_eq!(labels(&state), [("▼ Pozor".to_owned(), Some(2))]);
}

/// Bod uvnitř znaku na indexu `index` (relativní k widgetu).
fn point_of(state: &mut EditorState, index: usize) -> Point {
    state.select_range(index..index);
    let rect = state.cursor_rect().expect("kurzor");
    Point::new(rect.x + 2.0, rect.y + rect.height / 2.0)
}

#[test]
fn ctrl_click_on_a_link_requests_a_new_tab_and_elsewhere_adds_a_cursor() {
    let text = "Viz [[Samar#Cíl|projekt]] a konec";
    let mut state = state(text);
    let inside = point_of(&mut state, 8);
    state.apply(Action::AddCursor(inside));
    let request = state.take_link_request().expect("žádost o otevření");
    assert!(request.new_tab);
    assert_eq!(request.link.target, "Samar");
    assert_eq!(request.link.heading.as_deref(), Some("Cíl"));
    assert_eq!(state.editor().selections().len(), 1);
    assert!(state.take_link_request().is_none());

    let outside = point_of(&mut state, 1);
    state.select_range(text.chars().count()..text.chars().count());
    state.apply(Action::AddCursor(outside));
    assert!(state.take_link_request().is_none());
    assert_eq!(state.editor().selections().len(), 2);
}

#[test]
fn tapping_a_rendered_link_follows_it_in_live_preview() {
    let text = "abcdefghij\nViz [[Samar]] konec";
    let mut state = state(text);
    let x0 = point_of(&mut state, 0).x;
    let width = point_of(&mut state, 1).x - x0;
    let y = point_of(&mut state, 12).y;
    // Kurzor na prvním řádku: odkaz na druhém je vykreslený („Viz Samar konec“).
    state.select_range(0..0);
    let on_link = Point::new(x0 + width * 6.0, y);
    assert!(state.tap_link(on_link).is_some());
    state.apply(Action::FollowLink(on_link));
    let request = state.take_link_request().expect("žádost o otevření");
    assert!(!request.new_tab);
    assert_eq!(request.link.target, "Samar");

    // Na řádku s kurzorem je vidět zdroj, klepnutí patří úpravám.
    state.select_range(12..12);
    assert!(state.tap_link(Point::new(x0 + width * 7.0, y)).is_none());

    // Mimo Live Preview klepnutí odkaz neotevírá (čtení ho otevře klikem).
    state.select_range(0..0);
    state.set_mode(EditorMode::Source);
    assert!(state.tap_link(on_link).is_none());
}

#[test]
fn plain_click_on_a_rendered_link_follows_it_in_live_preview_but_not_beside_it() {
    let text = "abcdefghij\nViz [[Samar]]";
    let mut state = state(text);
    let x0 = point_of(&mut state, 0).x;
    let width = point_of(&mut state, 1).x - x0;
    let y = point_of(&mut state, 12).y;
    state.select_range(0..0);
    let click = |state: &mut EditorState, x: f32| {
        state.apply(Action::Click {
            point: Point::new(x, y),
            kind: click::Kind::Single,
            extend: false,
        });
    };
    // Klik daleko vpravo od odkazu na konci řádku přesune kurzor, odkaz neotevře.
    click(&mut state, x0 + width * 40.0);
    assert!(state.take_link_request().is_none());
    assert_eq!(state.editor().cursor().line, 1);

    // Kurzor zpátky na první řádek: klik na vykreslený odkaz ho otevře ve stejném tabu.
    state.select_range(0..0);
    click(&mut state, x0 + width * 5.5);
    let request = state
        .take_link_request()
        .expect("klik na odkaz v Live Preview");
    assert!(!request.new_tab);
    assert_eq!(request.link.target, "Samar");
    assert_eq!(state.editor().cursor().line, 0, "kurzor se nehne");
}

#[test]
fn plain_click_follows_links_only_in_reading_mode() {
    let text = "Viz [[Samar]] a [text](Jiná.md)";
    let mut state = state(text);
    let inside = point_of(&mut state, 7);
    state.apply(Action::Click {
        point: inside,
        kind: click::Kind::Single,
        extend: false,
    });
    assert!(state.take_link_request().is_none());

    state.set_mode(EditorMode::Reading);
    state.apply(Action::Click {
        point: inside,
        kind: click::Kind::Single,
        extend: false,
    });
    let request = state.take_link_request().expect("klik v režimu čtení");
    assert!(!request.new_tab);
    assert_eq!(request.link.target, "Samar");
}

#[test]
fn goto_fragment_moves_the_cursor_to_a_heading_or_block() {
    let text = "# A\núvod\n\n## Cíl\ntext\n\nodstavec ^ab\n";
    let mut state = state(text);
    assert!(state.goto_fragment(Some("cíl"), None));
    assert_eq!(state.editor().cursor().line, 3);
    assert!(state.goto_fragment(None, Some("ab")));
    assert_eq!(state.editor().cursor().line, 6);
    assert!(!state.goto_fragment(Some("Nic"), None));
}

fn label_texts(state: &EditorState) -> Vec<String> {
    state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Label { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn note_embeds_are_requested_once_and_drawn_as_a_panel_away_from_the_cursor() {
    let mut state = live("úvod\n\n![[Plán#Cíl]]\n\nkonec");
    let key = super::embeds::EmbedKey {
        target: "Plán".into(),
        heading: Some("Cíl".into()),
        block: None,
    };
    assert_eq!(state.wanted_embeds(), std::slice::from_ref(&key));
    assert!(state.wanted_embeds().is_empty());

    // Dokud obsah nepřišel, panel ukazuje jen název a zabírá jeden řádek navíc.
    assert!(label_texts(&state).contains(&"Plán › Cíl".to_owned()));
    let loading = state.layout_line_height(2);

    state.set_embed(
        key.clone(),
        Some(super::Embedded {
            path: "Plán.md".into(),
            title: "Plán".into(),
            text: "## Cíl\nPrvní odstavec.\n\nDruhý odstavec.".into(),
            fragment_missing: false,
            line: 0,
        }),
    );
    let shown = label_texts(&state);
    assert!(shown.contains(&"Plán › Cíl".to_owned()), "{shown:?}");
    // Obsah sází vnořený editor v režimu čtení (#271), nadpis z titulku se neopakuje.
    let preview = state.embed_preview(&key).expect("náhled embedu");
    assert_eq!(
        preview.editor().text(),
        "První odstavec.\n\nDruhý odstavec."
    );
    assert_eq!(preview.mode(), EditorMode::Reading);
    assert_eq!(embed_rects(&state).len(), 1);
    assert!(state.layout_line_height(2) > loading + state.line_height());

    // Kurzor na řádku embedu ukáže zdroj místo panelu.
    state.select_range(8..8);
    assert_eq!(state.editor().cursor().line, 2);
    assert!(embed_rects(&state).is_empty());

    // Po změně poznámek se zeptá znovu, ale dosavadní obsah zůstává.
    state.refresh_embeds();
    assert_eq!(state.wanted_embeds().len(), 1);
}

/// Plochy vysázených embedů (`Decor::Embed`) a jejich klíče.
fn embed_rects(state: &EditorState) -> Vec<(Rectangle, super::embeds::EmbedKey)> {
    state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Embed { rect, key } => Some((rect, key)),
            _ => None,
        })
        .collect()
}

/// Obsah embedu poznámky `title` v kořeni vaultu (`title.md`).
fn embedded(title: &str, text: &str) -> Option<super::Embedded> {
    embedded_at(&format!("{title}.md"), title, text)
}

fn embedded_at(path: &str, title: &str, text: &str) -> Option<super::Embedded> {
    Some(super::Embedded {
        path: path.into(),
        title: title.into(),
        text: text.into(),
        fragment_missing: false,
        line: 0,
    })
}

fn embed_key(target: &str) -> super::embeds::EmbedKey {
    super::embeds::EmbedKey {
        target: target.into(),
        heading: None,
        block: None,
    }
}

#[test]
fn embed_preview_is_typeset_like_live_preview() {
    let mut state = live("úvod\n\n![[Plán]]\n\nkonec");
    let key = embed_key("Plán");
    assert_eq!(state.wanted_embeds(), std::slice::from_ref(&key));
    state.set_embed(
        key.clone(),
        embedded(
            "Plán",
            "# Plán\n\n**Tučně** a *kurzíva* s [[Cíl]].\n\n- [ ] úkol\n- [x] hotovo\n\n| A | B |\n|---|---|\n| 1 | 2 |\n",
        ),
    );
    let preview = state.embed_preview(&key).expect("náhled embedu");
    // Úvodní nadpis nese titulek panelu, obsah začíná odstavcem.
    assert!(preview.editor().text().starts_with("**Tučně**"));
    // Tučné písmo jako v Live Preview, úkoly se zaškrtávátky, tabulka s mřížkou.
    assert!(preview.style_at(0, 3).1, "tučně");
    assert_eq!(preview.task_boxes().len(), 2);
    assert!(
        preview
            .decorations()
            .iter()
            .any(|decor| matches!(decor, Decor::Grid(_))),
        "mřížka tabulky"
    );
    // Panel je vysoký jako titulek a vysázený obsah.
    let rects = embed_rects(&state);
    assert_eq!(rects.len(), 1);
    let (rect, _) = &rects[0];
    assert!(rect.height > 4.0 * state.line_height(), "{rect:?}");
    assert!(state.layout_line_height(2) >= rect.height + state.line_height());
}

#[test]
fn a_link_inside_an_embed_opens_with_a_click() {
    let mut state = live("úvod\n\n![[Plán]]\n\nkonec");
    let key = embed_key("Plán");
    let _ = state.wanted_embeds();
    state.set_embed(key, embedded("Plán", "[[Cíl odkazu]] [[Cíl odkazu]]"));
    let (rect, _) = embed_rects(&state)
        .into_iter()
        .next()
        .expect("plocha embedu");
    let point = Point::new(rect.x + 4.0, rect.y + rect.height / 2.0);
    let (span, source) = state.embed_link_at(point).expect("odkaz v embedu");
    assert_eq!(span.link.target, "Cíl odkazu");
    // Cíl se hledá od vložené poznámky, ne od otevřené.
    assert_eq!(source, "Plán.md");
    click_at(&mut state, point.x, point.y);
    let request = state.take_link_request().expect("klik otevře odkaz");
    assert!(!request.new_tab);
    assert_eq!(request.link.target, "Cíl odkazu");
    assert_eq!(request.source, "Plán.md");
    // Kurzor zůstal mimo řádek embedu, panel je pořád vykreslený.
    assert_eq!(state.editor().cursor().line, 0);
}

#[test]
fn cyclic_embeds_are_not_typeset_and_show_a_warning() {
    let mut state = live("úvod\n\n![[B]]\n\nkonec");
    state.set_note_path(Some("Složka/A.md"));
    let b = embed_key("B");
    assert_eq!(state.wanted_embeds(), std::slice::from_ref(&b));
    state.set_embed(
        b.clone(),
        embedded("B", "Text B.\n\n![[A]]\n\n![[Jiná/A]]\n\n![[C]]"),
    );
    // Embedy v B se hledají od B; cyklus se pozná až podle cesty v odpovědi indexu.
    let wanted = state.wanted_embeds();
    assert_eq!(wanted.len(), 3, "{wanted:?}");
    assert!(
        wanted.iter().all(|query| query.from == "B.md"),
        "{wanted:?}"
    );
    let query = |target: &str| super::EmbedQuery {
        from: "B.md".into(),
        key: embed_key(target),
    };
    // ![[A]] vede zpátky do otevřené Složka/A.md: nesází se a panel ukáže varování.
    state.set_embed(
        query("A"),
        embedded_at("Složka/A.md", "A", "Text A.\n\n![[B]]"),
    );
    // Poznámka se stejným názvem v jiné složce cyklus není.
    state.set_embed(query("Jiná/A"), embedded_at("Jiná/A.md", "A", "Jiné A."));
    let preview = state.embed_preview(&b).expect("náhled B");
    assert!(preview.embed_preview(&embed_key("A")).is_none());
    assert!(preview.embed_preview(&embed_key("Jiná/A")).is_some());
    assert!(
        label_texts(preview).iter().any(|l| l.contains("zpátky")),
        "{:?}",
        label_texts(preview)
    );
    // Cyklický embed se dál nenačítá.
    assert!(state.wanted_embeds().is_empty());
    // Embed vlastní sekce v C míří do C (hledá se od C).
    state.set_embed(query("C"), embedded("C", "![[#Cíl]]\n\n## Cíl\nobsah C"));
    let wanted = state.wanted_embeds();
    assert_eq!(
        wanted,
        [super::EmbedQuery {
            from: "C.md".into(),
            key: super::embeds::EmbedKey {
                target: String::new(),
                heading: Some("Cíl".into()),
                block: None,
            },
        }]
    );
}

#[test]
fn images_inside_an_embed_are_drawn() {
    let (_dir, mut state) = with_image("úvod\n\n![[Plán]]\n\nkonec", 120, 60);
    let key = embed_key("Plán");
    let _ = state.wanted_embeds();
    state.set_embed(
        key.clone(),
        embedded("Plán", "Obrázek:\n\n![[a.png]]\n\nkonec"),
    );
    let preview = state.embed_preview(&key).expect("náhled embedu");
    let images = preview.image_rects();
    assert_eq!(images.len(), 1, "{images:?}");
    let (rect, loaded) = &images[0];
    assert_eq!((loaded.width, loaded.height), (120, 60));
    assert_eq!((rect.width, rect.height), (120.0, 60.0));
    // Panel je vyšší o obrázek.
    let (area, _) = embed_rects(&state)
        .into_iter()
        .next()
        .expect("plocha embedu");
    assert!(area.height >= 60.0 + 2.0 * state.line_height(), "{area:?}");
}

#[test]
fn nested_embeds_stop_at_the_depth_limit() {
    let mut state = live("úvod\n\n![[N1]]\n\nkonec");
    state.set_note_path(Some("N0.md"));
    let mut wanted = state.wanted_embeds();
    for level in 1..=super::embeds::MAX_DEPTH + 1 {
        assert_eq!(wanted, [embed_key(&format!("N{level}"))], "úroveň {level}");
        let next = level + 1;
        state.set_embed(
            wanted[0].clone(),
            embedded(
                &format!("N{level}"),
                &format!("Úroveň {level}.\n\n![[N{next}]]"),
            ),
        );
        wanted = state.wanted_embeds();
    }
    // Dál se nic nenačítá: úrovně 1 až MAX_DEPTH mají náhled, embed v nejhlubší je text.
    assert!(wanted.is_empty(), "{wanted:?}");
    let mut preview: &EditorState = &state;
    for level in 1..=super::embeds::MAX_DEPTH {
        preview = preview
            .embed_preview(&embed_key(&format!("N{level}")))
            .unwrap_or_else(|| panic!("náhled úrovně {level}"));
    }
    let deepest = format!("N{}", super::embeds::MAX_DEPTH + 1);
    assert!(preview.embed_preview(&embed_key(&deepest)).is_none());
    let text = format!("Úroveň {}.", super::embeds::MAX_DEPTH + 1);
    assert!(
        label_texts(preview).contains(&text),
        "{:?}",
        label_texts(preview)
    );
}

#[test]
fn missing_embed_target_shows_a_warning_panel_and_attachments_are_not_embeds() {
    let mut state = live("![[Nikde]]\n\n![[obr.png]]\n\n![[plán.pdf]]\n\nkonec");
    let wanted = state.wanted_embeds();
    assert_eq!(wanted.len(), 1);
    state.set_embed(wanted[0].clone(), None);
    state
        .select_range(state.editor().text().chars().count()..state.editor().text().chars().count());
    assert!(label_texts(&state).iter().any(|l| l.contains("neexistuje")));
}

#[test]
fn highlights_are_filled_with_their_color_and_the_text_stays_readable() {
    let state = live("a ==výchozí== b <mark style=\"background: #BBFABBA6;\">zelená</mark> c");
    let fills = state.fill_rects();
    assert_eq!(fills.len(), 2);
    assert!(fills.iter().all(|(rect, _)| rect.width > 5.0));
    assert_eq!(fills[0].1, test_colors().default_fill);
    assert_eq!(
        fills[1].1,
        iced::Color::from_rgba8(0xbb, 0xfa, 0xbb, f32::from(0xa6_u8) / 255.0)
    );
    // Na světlém podbarvení je písmo černé.
    let at = "a ==".len();
    assert_eq!(state.style_at(0, at).0, Some((0, 0, 0)));
    // Mimo zvýraznění se podbarvení nekreslí.
    assert!(live("obyčejný text").fill_rects().is_empty());
}

#[test]
fn text_on_a_dark_fill_turns_white() {
    let colors = test_colors();
    let dark_red = iced::Color::from_rgba8(0x80, 0, 0, 1.0);
    assert_eq!(colors.text_on(dark_red), iced::Color::WHITE);
    assert_eq!(colors.text_on(colors.default_fill), iced::Color::BLACK);
}

#[test]
fn span_and_font_color_the_text() {
    let state =
        live("<span style=\"color: #f9e2af\">žlutý</span> <font color=\"#112233\">x</font>");
    let first = "<span style=\"color: #f9e2af\">".len();
    assert_eq!(state.style_at(0, first).0, Some((0xf9, 0xe2, 0xaf)));
    let second = state.editor().text().find(">x<").unwrap() + 1;
    assert_eq!(state.style_at(0, second).0, Some((0x11, 0x22, 0x33)));
}

#[test]
fn tags_get_their_own_color_only_when_enabled() {
    let plain = live("#projekt a #stav/hotovo");
    assert_eq!(plain.style_at(0, 1).0, Some((6, 6, 6)));
    assert_eq!(plain.style_at(0, 14).0, Some((6, 6, 6)));

    let mut colored = live("#projekt a #stav/hotovo");
    colored.set_syntax(Some(super::SyntaxColors {
        colored_tags: true,
        ..test_colors()
    }));
    let first = colored.style_at(0, 1).0.expect("barva tagu");
    let second = colored.style_at(0, 14).0.expect("barva tagu");
    assert_ne!(first, (6, 6, 6));
    assert_ne!(first, second);
    // Stejný tag má všude stejnou barvu.
    let again = {
        let mut other = live("x #projekt");
        other.set_syntax(Some(super::SyntaxColors {
            colored_tags: true,
            ..test_colors()
        }));
        other.style_at(0, 3).0
    };
    assert_eq!(Some(first), again);
}

#[test]
fn ctrl_click_jumps_between_a_footnote_reference_and_its_definition() {
    let text = "Věta[^1] konec.\n\n[^1]: Definice.";
    // Ve zdrojovém režimu se při přesunu kurzoru sazba neposouvá, takže bod sedí.
    let mut state = colored(text);
    let reference = point_of(&mut state, 5);
    state.select_range(text.chars().count()..text.chars().count());
    state.apply(Action::AddCursor(reference));
    // Skok na definici: kurzor je na řádku 2 a kurzorů je pořád jeden.
    assert_eq!(state.editor().cursor().line, 2);
    assert_eq!(state.editor().selections().len(), 1);
    // A zpátky na první odkaz.
    let definition = point_of(&mut state, text.chars().count() - 14);
    state.apply(Action::AddCursor(definition));
    assert_eq!(state.editor().cursor().line, 0);
}

#[test]
fn a_footnote_without_a_definition_does_not_move_the_cursor() {
    let mut state = colored("Věta[^x] konec.");
    state.select_range(14..14);
    let reference = point_of(&mut state, 5);
    state.select_range(14..14);
    state.apply(Action::AddCursor(reference));
    assert_eq!(state.editor().selections().len(), 2);
}

#[test]
fn comments_vanish_in_reading_mode_only() {
    let text = "Text %%skrytý komentář%% dál\n%%celý řádek%%\nkonec";
    let mut state = live(text);
    state.select_range(text.chars().count()..text.chars().count());
    let before = line_width(&state, 0);
    let comment_line_before = line_width(&state, 1);
    state.set_mode(EditorMode::Reading);
    assert!(line_width(&state, 0) < before - 40.0);
    assert!(line_width(&state, 1) < comment_line_before / 10.0);
    // Ve zdrojovém režimu zůstává komentář viditelný.
    let mut source = live(text);
    source.set_mode(EditorMode::Source);
    assert!(line_width(&source, 0) >= before - 1.0);
}

const TABLE: &str =
    "text\n| Název | Cena |\n| :-- | --: |\n| kůň | 5 |\n| dlouhý název | 1 234 |\nkonec";

/// Počet čar mřížky a rámečků tabulek mezi dekoracemi.
fn table_lines(state: &EditorState) -> usize {
    state
        .decorations()
        .iter()
        .filter(|decor| matches!(decor, Decor::Grid(_)))
        .count()
}

#[test]
fn rendered_table_aligns_columns_and_draws_a_grid() {
    let state = live(TABLE);
    // Obsah druhého sloupce začíná ve všech řádcích za stejnou hranicí; vpravo zarovnaná čísla
    // končí na stejném místě.
    let name = state.glyph_x(1, 2).expect("Název");
    let horse = state.glyph_x(3, 2).expect("kůň");
    assert!((name - horse).abs() < 0.5, "{name} {horse}");
    let price_header_end = state.glyph_x(1, 15).expect("za Cena");
    let five_end = state.glyph_x(3, 11).expect("za 5");
    assert!(
        (price_header_end - five_end).abs() < 0.5,
        "{price_header_end} {five_end}"
    );
    // Svislá čára mezi sloupci a vodorovná mezi řádky těla.
    assert_eq!(table_lines(&state), 2);
    // Oddělovací řádek je jen čára.
    assert!(state.layout_line_height(2) < 2.0);
}

#[test]
fn cursor_in_a_table_shows_its_source() {
    let mut state = live(TABLE);
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 1);
    assert_eq!(table_lines(&state), 0);
    assert!(state.layout_line_height(2) > 10.0);
    state.apply(Action::Move(Motion::DocEnd, false));
    assert_eq!(table_lines(&state), 2);
}

#[test]
fn source_mode_shows_tables_as_text() {
    let state = colored(TABLE);
    assert_eq!(table_lines(&state), 0);
    assert!(state.layout_line_height(2) > 10.0);
}

#[test]
fn tab_and_enter_move_between_cells_and_format_the_table() {
    let mut state = live("| a | b |\n|-|-|\n| 1 | 2 |");
    state.apply(Action::Move(Motion::Right, false));
    state.apply(Action::Move(Motion::Right, false));
    state.apply(Action::Indent);
    assert_eq!(
        state.editor().text(),
        "| a   | b   |\n| --- | --- |\n| 1   | 2   |"
    );
    assert_eq!(state.selected_text().as_deref(), Some("b"));
    state.apply(Action::Type('x'));
    state.apply(Action::Newline);
    assert_eq!(state.editor().cursor().line, 2);
    // Tab v poslední buňce přidá řádek.
    state.apply(Action::Indent);
    assert_eq!(state.editor().buffer().len_lines(), 4);
    // Enter na prázdném posledním řádku tabulku opustí.
    state.apply(Action::Newline);
    assert_eq!(
        state.editor().text(),
        "| a   | x   |\n| --- | --- |\n| 1   | 2   |\n"
    );
    assert_eq!(state.editor().cursor().line, 3);
    // Celé je to vrátitelné.
    for _ in 0..10 {
        state.apply(Action::Undo);
    }
    assert_eq!(state.editor().text(), "| a | b |\n|-|-|\n| 1 | 2 |");
}

#[test]
fn tab_outside_a_table_still_indents() {
    let mut state = live("- položka");
    state.apply(Action::Indent);
    assert_eq!(state.editor().text(), "\t- položka");
}

#[test]
fn pasting_from_a_spreadsheet_inserts_a_table() {
    let mut state = live("úvod");
    state.apply(Action::Move(Motion::LineEnd, false));
    state.apply(Action::Paste("a\tb\r\n1\t2\r\n".into()));
    assert_eq!(
        state.editor().text(),
        "úvod\n\n| a   | b   |\n| --- | --- |\n| 1   | 2   |"
    );
    let mut state = live("");
    state.apply(Action::Insert("a\tb\n1\t2".into()));
    assert_eq!(
        state.editor().text(),
        "a\tb\n1\t2",
        "Ctrl+Shift+V vloží text"
    );
    let mut state = live("```\n\n```");
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Paste("a\tb\n1\t2".into()));
    assert_eq!(
        state.editor().text(),
        "```\na\tb\n1\t2\n```",
        "v kódu zůstane text"
    );
}

#[test]
fn table_commands_and_formulas() {
    let mut state = live("| a | b |\n|---|---|\n| 1 | 2 |\n<!-- TBLFM: $2=$1*10 -->");
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Move(Motion::Down, false));
    assert!(state.table_op(samar_md::TableOp::InsertRowBelow));
    assert_eq!(state.editor().cursor().line, 3);
    state.apply(Action::Type('3'));
    assert!(state.table_formulas().is_ok());
    assert_eq!(
        state.editor().text(),
        "| a   | b   |\n| --- | --- |\n| 1   | 10  |\n| 3   | 30  |\n<!-- TBLFM: $2=$1*10 -->"
    );
    assert!(!state.table_op(samar_md::TableOp::DeleteColumn) || state.in_table());
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::Up, false));
    let mut outside = live("text");
    assert!(!outside.table_op(samar_md::TableOp::Format));
    assert!(outside.table_formulas().is_err());
}

#[test]
fn insert_table_puts_the_cursor_into_the_header() {
    let mut state = live("text");
    state.insert_table();
    assert_eq!(
        state.editor().text(),
        "text\n\n|     |     |\n| --- | --- |\n|     |     |"
    );
    assert_eq!(state.editor().cursor().line, 2);
    assert_eq!(state.editor().cursor().column, 2);
}

#[test]
fn an_inserted_table_is_separated_from_a_list_item_and_following_text() {
    // Prázdný řádek hned pod úkolem: tabulka se od úkolu oddělí prázdným řádkem.
    let mut state = live("- [ ] úkol\n\ndál");
    state.apply(Action::Move(Motion::Down, false));
    state.insert_table();
    assert_eq!(
        state.editor().text(),
        "- [ ] úkol\n\n|     |     |\n| --- | --- |\n|     |     |\n\ndál"
    );
    assert_eq!(state.editor().cursor().line, 2);
    assert_eq!(state.editor().cursor().column, 2);

    // Z řádku s textem: prázdný řádek před tabulkou i za ní, když pod ní pokračuje text.
    let mut state = live("- [ ] úkol\ndál");
    state.insert_table();
    assert_eq!(
        state.editor().text(),
        "- [ ] úkol\n\n|     |     |\n| --- | --- |\n|     |     |\n\ndál"
    );
    assert_eq!(state.editor().cursor().line, 2);
}

#[test]
fn reading_mode_renders_tables_and_ignores_table_keys() {
    let mut state = live(TABLE);
    state.set_mode(EditorMode::Reading);
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(table_lines(&state), 2);
    state.apply(Action::Indent);
    assert_eq!(state.editor().text(), TABLE);
}

#[test]
fn a_disabled_tables_module_leaves_tables_as_plain_text() {
    let mut state = live(TABLE);
    assert_eq!(table_lines(&state), 2);
    state.set_tables(false);
    // Žádná mřížka a oddělovací řádek je obyčejný řádek textu, ne čára.
    assert_eq!(table_lines(&state), 0);
    assert!(state.layout_line_height(2) > 10.0);
    state.set_tables(true);
    assert_eq!(table_lines(&state), 2);
    state.set_tables(false);
    // Tab a Enter v řádku se svislicemi odsadí a zalomí, tabulka se nezarovná.
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 1);
    assert!(!state.in_table());
    assert!(!state.table_op(samar_md::TableOp::Format));
    state.apply(Action::Indent);
    assert_eq!(state.editor().text(), format!("text\n\t{}", &TABLE[5..]));

    let mut state = live(TABLE);
    state.set_tables(false);
    state.apply(Action::Move(Motion::Down, false));
    state.apply(Action::Newline);
    assert_eq!(state.editor().text(), format!("text\n\n{}", &TABLE[5..]));

    // Vložení z tabulkového procesoru zůstane textem s tabulátory.
    let mut state = live("úvod");
    state.set_tables(false);
    state.apply(Action::Move(Motion::LineEnd, false));
    state.apply(Action::Paste("a\tb\n1\t2".into()));
    assert_eq!(state.editor().text(), "úvoda\tb\n1\t2");
}

const TOC: &str =
    "# Titul\n```toc\ntitle: Obsah\nminLevel: 2\n```\n## Úvod\ntext\n### Detail\n## Závěr";

/// Položky obsahu mezi dekoracemi: text a řádek nadpisu.
fn toc_entries(state: &EditorState) -> Vec<(String, usize)> {
    state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::TocEntry { text, line, .. } => Some((text, line)),
            _ => None,
        })
        .collect()
}

#[test]
fn toc_block_lists_headings_and_follows_edits() {
    let mut state = live(TOC);
    assert_eq!(
        toc_entries(&state),
        vec![
            ("Úvod".to_owned(), 5),
            ("Detail".to_owned(), 7),
            ("Závěr".to_owned(), 8)
        ]
    );
    // Úvodní ohrada nese titulek a tři položky, řádky s volbami jsou sbalené.
    let row = state.line_height();
    assert!(state.layout_line_height(1) > 3.5 * row);
    assert!(state.layout_line_height(2) < 2.0);
    // Nový nadpis se v obsahu objeví hned.
    state.apply(Action::Move(Motion::DocEnd, false));
    type_text(&mut state, "\n## Nový");
    assert_eq!(toc_entries(&state).last(), Some(&("Nový".to_owned(), 9)));
}

#[test]
fn clicking_a_toc_entry_moves_the_cursor_to_the_heading() {
    let mut state = live(TOC);
    state.apply(Action::GotoLine(7));
    assert_eq!(state.editor().cursor().line, 7);
    assert_eq!(state.editor().cursor().column, 0);
}

#[test]
fn source_mode_shows_the_toc_block_as_code() {
    let state = colored(TOC);
    assert!(toc_entries(&state).is_empty());
    assert!(state.layout_line_height(2) > 10.0);
}

/// Úkol z indexu pro testy bloku `tasks`.
fn indexed(path: &str, line: usize, status: char, title: &str) -> samar_index::IndexedTask {
    samar_index::IndexedTask {
        path: path.to_owned(),
        line,
        depth: 0,
        parent: None,
        status,
        title: title.to_owned(),
        text: title.to_owned(),
        due: None,
        scheduled: None,
        start: None,
        created: None,
        done: None,
        cancelled: None,
        priority: None,
        recurrence: None,
        id: None,
        depends_on: Vec::new(),
        heading: None,
    }
}

/// Úkoly z výsledků bloků `tasks` a popisky (skupiny, počet).
fn query_rows(state: &EditorState) -> (Vec<(String, Option<String>)>, Vec<String>) {
    let mut tasks = Vec::new();
    let mut labels = Vec::new();
    for decor in state.decorations() {
        match decor {
            Decor::TaskEntry { text, backlink, .. } => tasks.push((text, backlink)),
            Decor::Label { text, .. } => labels.push(text),
            _ => {}
        }
    }
    (tasks, labels)
}

#[test]
fn tasks_block_shows_query_results_and_handles_clicks() {
    let text = "úvod\n```tasks\nnot done\ngroup by filename\n```\n- [ ] Tady";
    let mut state = live(text);
    let settings = TaskSettings {
        all: std::sync::Arc::new(vec![
            indexed("Jinde.md", 3, ' ', "Venku"),
            indexed("Jinde.md", 4, 'x', "Hotovo"),
            indexed("Tady.md", 5, ' ', "Tady"),
        ]),
        done_date: false,
        ..TaskSettings::default()
    };
    state.set_note_path(Some("Tady.md"));
    state.set_tasks(std::sync::Arc::new(settings));
    let (tasks, labels) = query_rows(&state);
    assert_eq!(
        tasks,
        [
            ("Venku".to_owned(), Some("Jinde".to_owned())),
            ("Tady".to_owned(), Some("Tady".to_owned())),
        ]
    );
    assert!(labels.contains(&"Jinde".to_owned()) && labels.contains(&"2 úkoly".to_owned()));

    // Úkol z této poznámky se přepne v editoru, z jiné se předá aplikaci.
    state.apply(Action::QueryToggle {
        path: "Tady.md".into(),
        line: 5,
        text: "Tady".into(),
    });
    assert!(state.editor().text().ends_with("- [x] Tady"));
    assert_eq!(state.take_task_request(), None);
    state.apply(Action::QueryToggle {
        path: "Jinde.md".into(),
        line: 3,
        text: "Venku".into(),
    });
    assert_eq!(
        state.take_task_request(),
        Some(super::TaskRequest::Toggle {
            path: "Jinde.md".into(),
            line: 3,
            text: "Venku".into()
        })
    );
    // Změněný řádek se nepřepne.
    state.apply(Action::QueryToggle {
        path: "Tady.md".into(),
        line: 5,
        text: "Něco jiného".into(),
    });
    assert!(state.editor().text().ends_with("- [x] Tady"));

    // Chyba dotazu se ukáže v bloku, ve zdrojovém režimu se blok nevykreslí.
    let mut broken = live("úvod\n```tasks\nnesmysl\n```");
    broken.set_tasks(std::sync::Arc::new(TaskSettings::default()));
    let (_, labels) = query_rows(&broken);
    assert!(
        labels.iter().any(|l| l.starts_with("Chyba dotazu")),
        "{labels:?}"
    );
    broken.set_mode(EditorMode::Source);
    assert!(query_rows(&broken).1.is_empty());
}

#[test]
fn blocks_of_disabled_modules_are_plain_code() {
    let mut state = live("úvod\n# Nadpis\n```toc\n```\n```tasks\nnot done\n```");
    let rendered = |state: &EditorState| {
        state
            .decorations()
            .iter()
            .filter(|d| {
                matches!(d, Decor::TocEntry { .. })
                    || matches!(d, Decor::Label { text, .. } if text.ends_with("úkolů"))
            })
            .count()
    };
    assert_eq!(rendered(&state), 2);
    state.set_blocks(std::collections::BTreeSet::new());
    assert_eq!(rendered(&state), 0);
    state.set_blocks(std::collections::BTreeSet::from(["toc"]));
    assert_eq!(rendered(&state), 1);
}

fn diagrams(state: &EditorState) -> Vec<Decor> {
    state
        .decorations()
        .into_iter()
        .filter(|decor| matches!(decor, Decor::Diagram { .. }))
        .collect()
}

#[test]
fn mermaid_fence_is_drawn_as_a_diagram_and_unsupported_types_stay_code() {
    let mut state = live("úvod\n```mermaid\nflowchart TD\nA --> B\n```\nkonec");
    let drawn = diagrams(&state);
    assert_eq!(drawn.len(), 1);
    let Decor::Diagram { rect, source, .. } = &drawn[0] else {
        unreachable!()
    };
    assert_eq!(source, "flowchart TD\nA --> B");
    assert!(rect.width > 40.0 && rect.height > 40.0);

    // Vypnutý modul: blok je obyčejný kód.
    state.set_blocks(std::collections::BTreeSet::new());
    assert!(diagrams(&state).is_empty());

    // Nepodporovaný typ zůstane zdrojem.
    let gantt = live("úvod\n```mermaid\njourney\ntitle X\n```\nkonec");
    assert!(diagrams(&gantt).is_empty());
}

#[test]
fn mermaid_block_reserves_the_height_of_the_diagram() {
    let source = live("a\n```mermaid\nflowchart TD\nA --> B\nB --> C\n```\nb");
    let plain = live("a\n```rust\nflowchart TD\nA --> B\nB --> C\n```\nb");
    let height = |state: &EditorState| state.layout_line_height(1);
    assert!(height(&source) > height(&plain) + 20.0);
    assert!(!diagrams(&source).is_empty());
}

fn inline_maths(state: &EditorState) -> Vec<Decor> {
    state
        .decorations()
        .into_iter()
        .filter(|decor| matches!(decor, Decor::Math { display: false, .. }))
        .collect()
}

#[test]
fn inline_math_is_drawn_over_its_hidden_source_until_the_cursor_enters_the_line() {
    let state_text = "úvod\n\nvzorec $x^2$ a $\\frac{a}{b}$ v textu\n\nkonec";
    let mut state = live(state_text);
    // Kurzor je na prvním řádku, vzorce jsou vykreslené.
    let drawn = inline_maths(&state);
    assert_eq!(drawn.len(), 2);
    let Decor::Math { rect, latex, .. } = &drawn[0] else {
        unreachable!()
    };
    assert_eq!(latex, "x^2");
    assert!(rect.width > 2.0 && rect.height > 2.0);
    // Další vzorec je vpravo od prvního.
    let Decor::Math { rect: second, .. } = &drawn[1] else {
        unreachable!()
    };
    assert!(second.x > rect.x + rect.width, "{rect:?} {second:?}");

    // Kurzor na řádku se vzorci ukáže zdroj.
    state.apply(Action::GotoLine(2));
    assert!(inline_maths(&state).is_empty());
    // A po odchodu se vzorce vrátí.
    state.apply(Action::GotoLine(0));
    assert_eq!(inline_maths(&state).len(), 2);
}

#[test]
fn dollars_in_table_formulas_and_comments_are_not_math() {
    let text = "úvod\n\n| a | b |\n| - | - |\n| 1 | 2 |\n<!-- TBLFM: $2=$1*$1 :: @>$2=sum(@2..@-1) -->\n\n%% $x^2$ %% a $y^2$\n";
    let state = live(text);
    let drawn = inline_maths(&state);
    // Jen $y^2$ mimo komentář; vzorce tabulky a komentář zůstanou skryté (#213).
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    let Decor::Math { latex, .. } = &drawn[0] else {
        unreachable!()
    };
    assert_eq!(latex, "y^2");
}

#[test]
fn inline_math_stays_source_in_source_mode_and_for_prices() {
    let mut state = live("a\n\ncena 5 $ a 10 $ není vzorec\n\nvzorec $x$");
    assert_eq!(inline_maths(&state).len(), 1, "jen $x$");
    state.set_mode(EditorMode::Source);
    assert!(inline_maths(&state).is_empty());
}

fn texts(state: &EditorState) -> Vec<(String, Rectangle)> {
    state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Text { text, rect, .. } => Some((text, rect)),
            _ => None,
        })
        .collect()
}

fn text_rect(state: &EditorState, text: &str) -> Rectangle {
    texts(state)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("text {text:?} se nevykreslil"))
        .1
}

#[test]
fn columns_block_draws_its_columns_side_by_side() {
    let mut state = live("úvod\n```columns\nvlevo\n---\nvpravo\n```\nkonec");
    let left = text_rect(&state, "vlevo");
    let right = text_rect(&state, "vpravo");
    assert!(right.x > left.x + 20.0, "{left:?} {right:?}");
    assert!((right.y - left.y).abs() < 0.5);
    state.set_blocks(std::collections::BTreeSet::new());
    assert!(texts(&state).iter().all(|(t, _)| t != "vlevo"));
}

#[test]
fn timeline_block_draws_dates_and_events() {
    let state = live("úvod\n```timeline\n- [2004] Facebook\n- [1998] Google\n```\nkonec");
    let google = text_rect(&state, "1998");
    let facebook = text_rect(&state, "2004");
    assert!(google.y < facebook.y, "řazeno podle data");
    assert!(texts(&state).iter().any(|(t, _)| t == "Facebook"));
}

#[test]
fn statblock_block_draws_a_card_and_reports_yaml_errors() {
    let state =
        live("úvod\n```statblock\nname: Goblin\nac: 15\nstats: [8, 14, 10, 10, 8, 8]\n```\nkonec");
    assert!(texts(&state).iter().any(|(t, _)| t == "Goblin"));
    assert!(texts(&state).iter().any(|(t, _)| t == "8 (-1)"));
    let broken = live("úvod\n```statblock\nac: 15\n```\nkonec");
    assert!(texts(&broken).iter().any(|(t, _)| t.contains("name")));
}

#[test]
fn a_long_note_is_colored_in_batches_and_ends_up_fully_colored() {
    let text = "# Nadpis\n".repeat(1500);
    let mut state = colored(&text);
    // Hned po otevření je obarvené jen první okno, zbytek čeká na dávky.
    assert_eq!(state.style_at(0, 0).0, Some((1, 1, 1)));
    assert_eq!(state.style_at(1400, 0).0, None);
    assert!(state.highlight_pending());
    let mut batches = 0;
    while state.highlight_step() {
        batches += 1;
        assert!(batches < 100, "dávky nekončí");
    }
    assert!(batches >= 1);
    assert!(!state.highlight_pending());
    assert_eq!(state.style_at(1400, 0).0, Some((1, 1, 1)));
    assert_eq!(state.style_at(1499, 0).0, Some((1, 1, 1)));
}

#[test]
fn the_context_menu_keeps_a_selection_under_the_pointer() {
    let mut state = state("foo bar\nbaz");
    let point = Point::new(0.0, 3.0);
    state.apply(Action::Click {
        point,
        kind: click::Kind::Double,
        extend: false,
    });
    assert_eq!(state.selected_text().as_deref(), Some("foo"));
    state.apply(Action::ContextMenu {
        point,
        window: point,
    });
    assert_eq!(state.selected_text().as_deref(), Some("foo"));
    assert!(state.take_context_request().is_some());
    // Mimo výběr přesune kurzor a výběr zruší.
    state.apply(Action::ContextMenu {
        point: Point::new(0.0, 30.0),
        window: point,
    });
    assert_eq!(state.selected_text(), None);
}

#[test]
fn dragging_after_a_double_click_keeps_the_word() {
    let mut state = state("foo bar baz");
    // Dvojklik na „bar“ (znak 5), pak tažení (chvění prstu) na začátek slova a dál vpravo.
    let bar = Point::new(5.0 * 8.0 + 2.0, 3.0);
    state.apply(Action::Click {
        point: bar,
        kind: click::Kind::Double,
        extend: false,
    });
    let word = state.selected_text();
    assert!(word.as_deref().is_some_and(|w| !w.trim().is_empty()));
    state.apply(Action::Drag(Point::new(4.0 * 8.0, 3.0)));
    assert_eq!(state.selected_text(), word);
    state.apply(Action::Drag(Point::new(400.0, 3.0)));
    assert!(state.selected_text().is_some_and(|t| t.ends_with("baz")));
}

#[test]
fn the_scrollbar_follows_and_moves_the_view() {
    assert_eq!(state("krátká poznámka").scrollbar(), None);
    let text: String = (0..200).map(|i| format!("řádek {i}\n")).collect();
    let mut state = state(&text);
    let (start, size) = state.scrollbar().expect("dlouhá poznámka má posuvník");
    assert_eq!(start, 0.0);
    assert!(size > 0.0 && size < 0.2, "{size}");
    state.apply(Action::ScrollTo(0.5));
    let (start, _) = state.scrollbar().expect("posuvník");
    assert!((start - 0.5).abs() < 0.02, "{start}");
    // Až na konec: poslední řádek zůstane dole, ne nahoře nad prázdnou plochou.
    state.apply(Action::ScrollTo(1.0));
    let (start, size) = state.scrollbar().expect("posuvník");
    assert!(start + size > 0.98 && start < 0.99, "{start} {size}");
    state.apply(Action::ScrollTo(0.0));
    assert_eq!(state.scrollbar().map(|(start, _)| start), Some(0.0));
}

#[test]
fn headings_fold_their_section_and_the_marker_unfolds_it() {
    let text = "# A\ntext a\n## B\ntext b\n# C\ntext c";
    let mut state = live(text);
    state.set_folding(true);
    state.apply(Action::Move(Motion::DocEnd, false));
    // Kurzor na prvním řádku (nadpis A), sbalí se jeho sekce až po nadpis C.
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::FoldAtCursor);
    for line in [1, 2, 3] {
        assert!(state.layout_line_height(line) < 2.0, "řádek {line}");
    }
    assert_eq!(
        state.layout_line_height(4),
        state.layout_line_height(4).max(10.0)
    );
    assert_eq!(state.fold_state_at_cursor(), Some(true));
    let marker = state
        .decorations()
        .into_iter()
        .find_map(|decor| match decor {
            Decor::Label {
                text,
                fold: Some(line),
                ..
            } if text == "⋯" => Some(line),
            _ => None,
        });
    assert_eq!(marker, Some(0));
    state.apply(Action::ToggleFold(0));
    assert!(state.layout_line_height(2) > 2.0);
}

#[test]
fn list_items_fold_their_children_and_the_cursor_inside_unfolds() {
    let text = "- a\n  - a1\n  - a2\n- b";
    let mut state = live(text);
    state.set_folding(true);
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::FoldAtCursor);
    assert!(state.layout_line_height(1) < 2.0);
    assert!(state.layout_line_height(2) < 2.0);
    assert!(state.layout_line_height(3) > 2.0);
    // Šipka dolů sbalené položky přeskočí na další viditelný řádek.
    state.apply(Action::Move(Motion::Down, false));
    assert_eq!(state.editor().cursor().line, 3);
    assert!(state.layout_line_height(1) < 2.0);
    // Kurzor do skrytého řádku (šipkou doprava z konce položky) sbalení zruší.
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::LineEnd, false));
    state.apply(Action::Move(Motion::Right, false));
    assert_eq!(state.editor().cursor().line, 1);
    assert!(state.layout_line_height(1) > 2.0);
}

#[test]
fn fold_all_and_disabled_folding() {
    let text = "# A\nx\n# B\ny";
    let mut state = live(text);
    state.set_folding(true);
    state.apply(Action::Move(Motion::DocEnd, false));
    state.apply(Action::FoldAll(true));
    assert!(state.layout_line_height(1) < 2.0);
    // Kurzor na posledním řádku ho rozbalí; sekce A zůstane sbalená.
    assert!(state.layout_line_height(3) > 2.0);
    state.apply(Action::FoldAll(false));
    assert!(state.layout_line_height(1) > 2.0);
    state.set_folding(false);
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::FoldAtCursor);
    assert!(state.layout_line_height(1) > 2.0);
}

#[test]
fn misspellings_are_underlined_until_the_word_changes_and_can_be_replaced() {
    let mut state = live("ahoj nejaky text");
    state.set_misspellings(vec![(0, 5..11, "nejaky".into(), vec!["nějaký".into()])]);
    let squiggles = || {
        state
            .decorations()
            .iter()
            .filter(|d| matches!(d, Decor::Squiggle(_)))
            .count()
    };
    assert_eq!(squiggles(), 1);
    // V režimu čtení se podtržení nekreslí.
    state.set_mode(EditorMode::Reading);
    assert!(
        !state
            .decorations()
            .iter()
            .any(|d| matches!(d, Decor::Squiggle(_)))
    );
    state.set_mode(EditorMode::LivePreview);
    state.apply(Action::Move(Motion::DocStart, false));
    for _ in 0..7 {
        state.apply(Action::Move(Motion::Right, false));
    }
    let found = state.misspelling_at_cursor().expect("slovo pod kurzorem");
    assert_eq!(found.2, "nejaky");
    state.replace_in_line(found.0, found.1, "nějaký");
    assert_eq!(state.editor().text(), "ahoj nějaký text");
    let squiggles = state
        .decorations()
        .iter()
        .filter(|d| matches!(d, Decor::Squiggle(_)))
        .count();
    assert_eq!(squiggles, 0);
}

#[test]
fn folding_and_wheel_zoom_survive_loading_another_note() {
    let mut state = live("# A\ntext\n");
    state.set_folding(true);
    state.set_wheel_zoom(false);
    state.load_text("# B\nobsah\n# C\n");
    assert!(!state.wheel_zoom());
    state.apply(Action::FoldAtCursor);
    assert_eq!(state.fold_state_at_cursor(), Some(true));
}

#[test]
fn hidden_list_items_draw_no_bullets() {
    let mut state = live("- a\n  - b\n  - c\n- d\n");
    state.set_folding(true);
    state.apply(Action::FoldAtCursor);
    state.apply(Action::Move(Motion::DocEnd, false));
    let dots = state
        .decorations()
        .iter()
        .filter(|decor| matches!(decor, Decor::Dot(_)))
        .count();
    assert_eq!(dots, 2, "jen viditelné položky a, d");
}

#[test]
fn word_count_after_edits_matches_counting_the_whole_text() {
    let mut state = state("---\ntags: a b c\n---\nPrvní řádek textu\n\nDruhý odstavec");
    let check = |state: &EditorState| {
        assert_eq!(
            state.text_stats(),
            samar_md::text_stats(&state.editor().text()),
            "{:?}",
            state.editor().text()
        );
    };
    check(&state);
    state.apply(Action::Move(Motion::DocEnd, false));
    type_text(&mut state, " a další slova\nnový řádek");
    check(&state);
    state.apply(Action::Move(Motion::DocStart, false));
    state.apply(Action::Move(Motion::Down, false));
    type_text(&mut state, "x\n---\n");
    check(&state);
    state.apply(Action::Undo);
    state.apply(Action::Undo);
    check(&state);
}

#[test]
fn line_numbers_skip_wrapped_rows_and_folded_lines_and_ignore_horizontal_scroll() {
    let text = format!("# A\n{}\n## B\ntext b\n# C", "slovo ".repeat(15));
    let mut doc = live(&text);
    doc.set_folding(true);
    assert!(doc.visual_rows(1) > 1);
    let (rows, total) = doc.line_numbers();
    assert_eq!(total, 5);
    let numbers: Vec<usize> = rows.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        numbers,
        [1, 2, 3, 4, 5],
        "zalomený řádek má jen jedno číslo"
    );
    assert!(rows.windows(2).all(|pair| pair[0].1 < pair[1].1));
    // Zalomený řádek 2 zabírá víc místa: číslo 3 je níž než o jeden řádek pod číslem 2.
    assert!(rows[2].1 - rows[1].1 > doc.line_height() * 1.5);

    // Sbalená sekce A skryje řádky 2–4, čísla mají jen viditelné řádky.
    doc.apply(Action::Move(Motion::DocEnd, false));
    doc.apply(Action::Move(Motion::DocStart, false));
    doc.apply(Action::FoldAtCursor);
    doc.apply(Action::Move(Motion::DocEnd, false));
    let numbers: Vec<usize> = doc.line_numbers().0.iter().map(|(n, _)| *n).collect();
    assert_eq!(numbers, [1, 5]);

    // Bez zalamování se řádek posouvá do strany, svislé polohy čísel zůstávají.
    let mut plain = state(&text);
    plain.set_wrap(false);
    let before = plain.line_numbers().0;
    plain.apply(Action::ScrollHorizontal(300.0));
    assert!(plain.horizontal_scroll() > 0.0);
    assert_eq!(plain.line_numbers().0, before);
}

#[test]
fn line_numbers_never_overlap_around_a_rendered_code_block() {
    // Uzavírací plot vykresleného bloku kódu je v Live Preview nízký řádek (jen spodní okraj
    // rámečku); jeho číslo by se tlačilo mezi čísla sousedních řádků.
    let mut doc = live("úvod\n\n```js\nlet a = 1;\nlet b = 2;\n```\n\nkonec");
    doc.apply(Action::Move(Motion::DocStart, false));
    let (rows, _) = doc.line_numbers();
    let numbers: Vec<usize> = rows.iter().map(|(n, _)| *n).collect();
    assert!(numbers.contains(&5) && numbers.contains(&8), "{numbers:?}");
    assert!(
        !numbers.contains(&6),
        "plot bez textu nemá číslo: {numbers:?}"
    );
    for pair in rows.windows(2) {
        assert!(
            pair[1].1 - pair[0].1 >= doc.line_height() * 0.75,
            "čísla {} a {} se překrývají: {rows:?}",
            pair[0].0,
            pair[1].0
        );
    }
}

#[test]
fn current_find_match_text_is_readable_on_its_solid_fill() {
    // Písmo aktuální shody má barvu čitelnou na plném podbarvení (#281): u tmavé barvy
    // zvýraznění z `test_colors` bílou. Tučné písmo zůstane, ostatní shody barvu nemění.
    let mut state = colored("hledat **slovo** a slovo\n");
    let white = Some((255, 255, 255));
    state.set_highlights(vec![9..14, 19..24], Some(0));
    assert_eq!(state.style_at(0, 9), (white, true));
    assert_eq!(state.style_at(0, 19), (None, false));
    assert_eq!(state.style_at(0, 0), (None, false));
    state.set_highlights(vec![9..14, 19..24], Some(1));
    assert_eq!(state.style_at(0, 9), (None, true));
    assert_eq!(state.style_at(0, 19), (white, false));
    state.set_highlights(Vec::new(), None);
    assert_eq!(state.style_at(0, 19), (None, false));
}

#[test]
fn a_tall_embed_reaching_below_the_bottom_edge_is_still_drawn() {
    // Panel embedu, jehož střed je pod spodním okrajem okna, se kreslí oříznutý (#281);
    // dřív ho `layout_runs` vynechalo podle polohy skrytého písma uprostřed řádku.
    let mut state = live("a\nb\nc\nd\ne\nf\ng\n![[Dlouhá]]\nkonec");
    let key = embed_key("Dlouhá");
    let _ = state.wanted_embeds();
    let body: String = (1..=30).map(|i| format!("řádek {i}\n\n")).collect();
    state.set_embed(key, embedded("Dlouhá", &body));
    let rects = embed_rects(&state);
    assert_eq!(rects.len(), 1, "panel embedu chybí");
    let (rect, _) = &rects[0];
    let viewport = 200.0;
    assert!(
        rect.y < viewport && rect.y + rect.height > viewport,
        "{rect:?}"
    );
    assert!(
        rect.y + rect.height / 2.0 > viewport,
        "střed pod okrajem: {rect:?}"
    );
    // Posunutý tak, že střed je nad horním okrajem, se panel kreslí také.
    state.apply(Action::Scroll(rect.y + rect.height * 0.7));
    assert_eq!(
        embed_rects(&state).len(),
        1,
        "panel nad horním okrajem chybí"
    );
}

#[test]
fn a_task_checkbox_inside_an_embed_toggles_the_task_in_the_source_note() {
    // Klik na zaškrtávátko v panelu embedu přepne úkol ve zdrojové poznámce (#281): řádek
    // v jejím souboru se spočítá z řádku úryvku a vynechaného úvodu náhledu. Kurzor
    // hlavního editoru ani posun se nemění.
    let mut state = live("úvod\n\n![[Plán]]\n\nkonec");
    state.set_note_path(Some("A.md"));
    let key = embed_key("Plán");
    let _ = state.wanted_embeds();
    // Úryvek začíná v souboru na řádku 3 (za frontmatterem); nadpis s titulkem a prázdný
    // řádek náhled vynechá, takže první úkol je řádek 5 souboru.
    state.set_embed(
        key.clone(),
        Some(super::Embedded {
            path: "Plán.md".into(),
            title: "Plán".into(),
            text: "# Plán\n\n- [ ] první\n- [x] druhý\n\n![[C]]".into(),
            fragment_missing: false,
            line: 3,
        }),
    );
    let nested = super::EmbedQuery {
        from: "Plán.md".into(),
        key: embed_key("C"),
    };
    assert_eq!(state.wanted_embeds(), std::slice::from_ref(&nested));
    state.set_embed(
        nested,
        Some(super::Embedded {
            path: "Složka/C.md".into(),
            title: "C".into(),
            text: "- [ ] vnořený".into(),
            fragment_missing: false,
            line: 7,
        }),
    );
    let (rect, _) = embed_rects(&state)
        .into_iter()
        .next()
        .expect("panel embedu");
    let preview = state.embed_preview(&key).expect("náhled");
    let boxes = preview.task_boxes();
    assert_eq!(boxes.len(), 2);
    let center = |task: &super::state::TaskRect, origin: Point| {
        Point::new(
            origin.x + task.rect.center_x(),
            origin.y + task.rect.center_y(),
        )
    };
    let origin = Point::new(rect.x, rect.y);
    assert_eq!(
        state.embed_task_at(center(&boxes[0], origin)),
        Some(("Plán.md".to_owned(), 5, "- [ ] první".to_owned()))
    );
    assert_eq!(
        state.embed_task_at(center(&boxes[1], origin)),
        Some(("Plán.md".to_owned(), 6, "- [x] druhý".to_owned()))
    );
    // Úkol ve vnořeném embedu míří do své poznámky.
    let (inner, _) = embed_rects(preview)
        .into_iter()
        .next()
        .expect("vnořený panel");
    let inner_box = preview
        .embed_preview(&embed_key("C"))
        .expect("vnořený náhled")
        .task_boxes()[0];
    let inner_origin = Point::new(rect.x + inner.x, rect.y + inner.y);
    assert_eq!(
        state.embed_task_at(center(&inner_box, inner_origin)),
        Some(("Složka/C.md".to_owned(), 7, "- [ ] vnořený".to_owned()))
    );
    // Mimo zaškrtávátko nic.
    assert_eq!(
        state.embed_task_at(Point::new(rect.x + 2.0, rect.y + 2.0)),
        None
    );

    // Přepnutí v jiné poznámce jde přes aplikaci (soubor na disku), editor se nehne.
    let cursor = state.editor().selection();
    let scroll = state.scrollbar();
    let (path, line, text) = state.embed_task_at(center(&boxes[0], origin)).unwrap();
    state.apply(Action::QueryToggle { path, line, text });
    assert_eq!(
        state.take_task_request(),
        Some(super::TaskRequest::Toggle {
            path: "Plán.md".into(),
            line: 5,
            text: "- [ ] první".into(),
        })
    );
    assert_eq!(state.editor().selection(), cursor);
    assert_eq!(state.scrollbar(), scroll);
    assert_eq!(state.editor().text(), "úvod\n\n![[Plán]]\n\nkonec");
}

#[test]
fn strikethrough_gets_a_line_through_the_text() {
    let state = live("x\n\na ~~škrtnuto~~ b");
    let rules: Vec<Rectangle> = state
        .decorations()
        .into_iter()
        .filter_map(|decor| match decor {
            Decor::Rule(rect) if rect.height <= 1.0 => Some(rect),
            _ => None,
        })
        .collect();
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert!(rules[0].width > 10.0);
}

#[test]
fn links_to_missing_notes_are_drawn_dimmed() {
    let missing: std::collections::HashSet<String> = ["nikde".to_owned()].into();
    let line = "viz [[Nikde|tam]], [[Je]] a ![[Nikde]]";
    assert_eq!(
        super::syntax::missing_link_ranges(line, &missing),
        vec![4..17],
        "jen odkaz na chybějící cíl, ne embed"
    );

    let mut state = live("x\n\nviz [[Nikde]] a [[Je]]");
    let before = state.style_at(2, 7);
    assert_eq!(before, state.style_at(2, 18), "bez údajů stejné barvy");
    state.set_missing_links(missing);
    assert_ne!(state.style_at(2, 7), state.style_at(2, 18));
}

#[test]
fn selected_text_keeps_its_layout_and_changes_only_the_colour() {
    let state = live("**tučně** a dlouhý text, který se v úzkém editoru zalomí\n- [ ] úkol");
    let color = iced::Color::BLACK;
    let copy = state.selected_text_buffer(color);
    let copy = copy.upgrade().expect("kopii drží stav editoru");
    let glyphs = |buffer: &cosmic_text::Buffer| -> Vec<(usize, usize, f32, f32)> {
        buffer
            .layout_runs()
            .flat_map(|run| {
                run.glyphs
                    .iter()
                    .map(move |g| (g.start, g.end, g.x, run.line_top))
            })
            .collect()
    };
    let original = state.raw_buffer().upgrade().expect("sazba editoru");
    assert!(!glyphs(&original).is_empty());
    assert_eq!(glyphs(&original), glyphs(&copy));
    // Beze změny se kopie nesází znovu.
    let again = state.selected_text_buffer(color).upgrade().expect("kopie");
    assert!(std::sync::Arc::ptr_eq(&copy, &again));
}
