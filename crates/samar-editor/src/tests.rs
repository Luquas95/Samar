use crate::{Buffer, Editor, LineEdit, Movement, Position};

fn typed(text: &str) -> Editor {
    let mut editor = Editor::new("");
    for c in text.chars() {
        editor.insert(&c.to_string());
    }
    editor
}

#[test]
fn buffer_lines_follow_newlines() {
    let buffer = Buffer::new("a\nbč\n");
    assert_eq!(buffer.len_lines(), 3);
    assert_eq!(buffer.line_text(1), "bč");
    assert_eq!(buffer.line_len_chars(1), 2);
    assert_eq!(buffer.line_text(2), "");
    assert_eq!(buffer.position(3), Position { line: 1, column: 1 });
    assert_eq!(
        buffer.index(Position {
            line: 1,
            column: 99
        }),
        4
    );
    assert_eq!(Buffer::new("").len_lines(), 1);
}

#[test]
fn types_czech_text() {
    let editor = typed("Příliš žluťoučký kůň úpěl ďábelské ódy");
    assert_eq!(editor.text(), "Příliš žluťoučký kůň úpěl ďábelské ódy");
    assert_eq!(editor.cursor().column, 38);
}

#[test]
fn insert_replaces_selection() {
    let mut editor = Editor::new("hello world");
    editor.set_selection(0, 5);
    editor.insert("Ahoj");
    assert_eq!(editor.text(), "Ahoj world");
    assert_eq!(editor.selection().head, 4);
}

#[test]
fn pasted_crlf_is_normalized() {
    let mut editor = Editor::new("");
    editor.insert("a\r\nb\rc");
    assert_eq!(editor.text(), "a\nb\nc");
}

#[test]
fn backspace_removes_whole_grapheme() {
    // „á“ jako a + kombinující čárka je jeden grafém, emoji s modifikátorem také.
    let mut editor = Editor::new("xa\u{301}y👍🏽");
    editor.move_cursor(Movement::DocEnd, false);
    editor.backspace();
    assert_eq!(editor.text(), "xa\u{301}y");
    editor.move_cursor(Movement::Left, false);
    editor.backspace();
    assert_eq!(editor.text(), "xy");
}

#[test]
fn delete_forward_and_at_boundaries() {
    let mut editor = Editor::new("ab\ncd");
    editor.set_selection(2, 2);
    editor.delete();
    assert_eq!(editor.text(), "abcd");
    editor.move_cursor(Movement::DocEnd, false);
    editor.delete();
    assert_eq!(editor.text(), "abcd");
    editor.move_cursor(Movement::DocStart, false);
    editor.backspace();
    assert_eq!(editor.text(), "abcd");
}

#[test]
fn horizontal_movement_crosses_lines_and_collapses_selection() {
    let mut editor = Editor::new("ab\ncd");
    editor.set_selection(2, 2);
    editor.move_cursor(Movement::Right, false);
    assert_eq!(editor.cursor(), Position { line: 1, column: 0 });
    editor.move_cursor(Movement::Left, false);
    assert_eq!(editor.cursor(), Position { line: 0, column: 2 });

    editor.set_selection(1, 4);
    editor.move_cursor(Movement::Left, false);
    assert_eq!(editor.selection().head, 1);
    editor.set_selection(1, 4);
    editor.move_cursor(Movement::Right, false);
    assert_eq!(editor.selection().head, 4);
}

#[test]
fn home_and_end_stay_on_line() {
    let mut editor = Editor::new("abc\ndefg");
    editor.set_selection(5, 5);
    editor.move_cursor(Movement::LineEnd, false);
    assert_eq!(editor.cursor(), Position { line: 1, column: 4 });
    editor.move_cursor(Movement::LineStart, false);
    assert_eq!(editor.cursor(), Position { line: 1, column: 0 });
    editor.set_selection(1, 1);
    editor.move_cursor(Movement::LineEnd, false);
    assert_eq!(editor.cursor(), Position { line: 0, column: 3 });
}

#[test]
fn up_down_keep_goal_column() {
    let mut editor = Editor::new("dlouhý řádek\nkrátký\ndlouhý řádek");
    editor.set_selection(10, 10);
    editor.move_cursor(Movement::Down, false);
    assert_eq!(editor.cursor(), Position { line: 1, column: 6 });
    editor.move_cursor(Movement::Down, false);
    assert_eq!(
        editor.cursor(),
        Position {
            line: 2,
            column: 10
        }
    );
    editor.move_cursor(Movement::Down, false);
    assert_eq!(editor.selection().head, editor.buffer().len_chars());
    editor.set_selection(3, 3);
    editor.move_cursor(Movement::Up, false);
    assert_eq!(editor.selection().head, 0);
}

#[test]
fn word_movement() {
    let mut editor = Editor::new("foo  bar, žluťoučký\nbaz");
    let mut stops = Vec::new();
    editor.set_selection(0, 0);
    for _ in 0..6 {
        editor.move_cursor(Movement::WordRight, false);
        stops.push(editor.selection().head);
    }
    assert_eq!(stops, [3, 8, 9, 19, 20, 23]);

    stops.clear();
    for _ in 0..6 {
        editor.move_cursor(Movement::WordLeft, false);
        stops.push(editor.selection().head);
    }
    assert_eq!(stops, [20, 19, 10, 8, 5, 0]);
}

#[test]
fn extending_selection_keeps_anchor() {
    let mut editor = Editor::new("abcdef");
    editor.set_selection(2, 2);
    editor.move_cursor(Movement::Right, true);
    editor.move_cursor(Movement::Right, true);
    editor.move_cursor(Movement::Left, true);
    assert_eq!(editor.selected_text().as_deref(), Some("c"));
    editor.select_all();
    assert_eq!(editor.selected_text().as_deref(), Some("abcdef"));
}

#[test]
fn double_click_range_and_line_range() {
    let editor = Editor::new("foo bar\nbaz");
    assert_eq!(editor.word_range(5), 4..7);
    assert_eq!(editor.word_range(7), 4..7);
    assert_eq!(editor.word_range(2), 0..3);
    assert_eq!(editor.word_range(3), 3..4);
    assert_eq!(editor.line_range(2), 0..8);
    assert_eq!(editor.line_range(9), 8..11);
}

#[test]
fn delete_word_and_cut() {
    let mut editor = Editor::new("foo bar baz");
    editor.move_cursor(Movement::DocEnd, false);
    editor.delete_word_backward();
    assert_eq!(editor.text(), "foo bar ");
    editor.set_selection(0, 3);
    assert_eq!(editor.delete_selection().as_deref(), Some("foo"));
    assert_eq!(editor.text(), " bar ");
    editor.set_selection(0, 0);
    editor.delete_word_forward();
    assert_eq!(editor.text(), " ");
}

#[test]
fn undo_merges_continuous_typing_per_word() {
    let mut editor = typed("ahoj světe");
    assert!(editor.undo()); // „světe“
    assert_eq!(editor.text(), "ahoj ");
    assert!(editor.undo()); // mezera
    assert_eq!(editor.text(), "ahoj");
    assert!(editor.undo());
    assert_eq!(editor.text(), "");
    assert!(!editor.undo());

    assert!(editor.redo());
    assert_eq!(editor.text(), "ahoj");
    assert!(editor.redo());
    assert!(editor.redo());
    assert_eq!(editor.text(), "ahoj světe");
    assert!(!editor.redo());
}

#[test]
fn moving_cursor_breaks_typing_group() {
    let mut editor = typed("ab");
    editor.move_cursor(Movement::Left, false);
    editor.insert("x");
    editor.insert("y");
    assert_eq!(editor.text(), "axyb");
    assert!(editor.undo());
    assert_eq!(editor.text(), "ab");
    assert!(editor.undo());
    assert_eq!(editor.text(), "");
}

#[test]
fn continuous_backspace_is_one_undo_step() {
    let mut editor = Editor::new("hello");
    editor.move_cursor(Movement::DocEnd, false);
    for _ in 0..3 {
        editor.backspace();
    }
    assert_eq!(editor.text(), "he");
    assert!(editor.undo());
    assert_eq!(editor.text(), "hello");
    assert_eq!(editor.selection().head, 5);
}

#[test]
fn continuous_delete_is_one_undo_step() {
    let mut editor = Editor::new("hello");
    editor.set_selection(1, 1);
    editor.delete();
    editor.delete();
    assert_eq!(editor.text(), "hlo");
    assert!(editor.undo());
    assert_eq!(editor.text(), "hello");
}

#[test]
fn undo_restores_selection_and_replaced_text() {
    let mut editor = Editor::new("hello world");
    editor.set_selection(6, 11);
    editor.insert("svět");
    assert!(editor.undo());
    assert_eq!(editor.text(), "hello world");
    assert_eq!(editor.selection().range(), 6..11);
    assert!(editor.redo());
    assert_eq!(editor.text(), "hello svět");
    assert_eq!(editor.selection().head, 10);
}

#[test]
fn new_edit_clears_redo() {
    let mut editor = typed("ab");
    assert!(editor.undo());
    editor.insert("z");
    assert!(!editor.redo());
}

#[test]
fn paste_and_newline_are_separate_undo_steps() {
    let mut editor = typed("ab");
    editor.insert("\n");
    editor.insert("cd");
    assert!(editor.undo());
    assert_eq!(editor.text(), "ab\n");
    assert!(editor.undo());
    assert_eq!(editor.text(), "ab");
}

#[test]
fn reports_line_edits() {
    let mut editor = Editor::new("a\nb\nc");
    editor.set_selection(1, 1);
    editor.insert("x");
    editor.insert("\ny");
    assert_eq!(
        editor.drain_line_edits(),
        [
            LineEdit {
                first_line: 0,
                removed_lines: 1,
                inserted_lines: 1
            },
            LineEdit {
                first_line: 0,
                removed_lines: 1,
                inserted_lines: 2
            },
        ]
    );
    editor.set_selection(0, editor.buffer().len_chars());
    editor.insert("");
    assert!(editor.drain_line_edits().is_empty());
    editor.delete_selection();
    assert_eq!(
        editor.drain_line_edits(),
        [LineEdit {
            first_line: 0,
            removed_lines: 4,
            inserted_lines: 1
        }]
    );
}

/// Zrcadlo řádků udržované jen z `LineEdit` musí vždy odpovídat bufferu.
#[test]
fn line_edits_keep_a_mirror_in_sync_under_random_edits() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let pieces = [
        "a",
        "ž",
        "\n",
        "\n\n",
        "ab\ncd",
        " ",
        "příliš\nžluťoučký\n",
        "x",
    ];

    let mut editor = Editor::new("start\nstřed\nkonec");
    let mut mirror: Vec<String> = (0..editor.buffer().len_lines())
        .map(|i| editor.buffer().line_text(i))
        .collect();

    for step in 0..2000 {
        let len = editor.buffer().len_chars();
        match random(8) {
            0 => editor.set_selection(random(len + 1), random(len + 1)),
            1 => editor.backspace(),
            2 => editor.delete(),
            3 => {
                editor.undo();
            }
            4 => {
                editor.redo();
            }
            5 => editor.move_cursor(Movement::WordLeft, random(2) == 0),
            _ => editor.insert(pieces[random(pieces.len())]),
        }
        // Zrcadlo se aktualizuje jen podle LineEdit; obsah nahrazených řádků se čte z bufferu.
        for edit in editor.drain_line_edits() {
            let range = edit.first_line..edit.first_line + edit.removed_lines;
            let replacement = (edit.first_line..edit.first_line + edit.inserted_lines)
                .map(|i| editor.buffer().line_text(i));
            mirror.splice(range, replacement);
        }
        let expected: Vec<String> = (0..editor.buffer().len_lines())
            .map(|i| editor.buffer().line_text(i))
            .collect();
        assert_eq!(mirror, expected, "krok {step}");
    }
}

#[test]
fn revision_changes_with_every_text_change_but_not_with_movement() {
    let mut editor = Editor::new("abc");
    let start = editor.revision();
    editor.move_cursor(Movement::DocEnd, false);
    editor.select_all();
    assert_eq!(editor.revision(), start);

    editor.insert("x");
    let edited = editor.revision();
    assert_ne!(edited, start);
    editor.undo();
    assert_ne!(editor.revision(), edited);
}

#[test]
fn replace_all_is_one_undo_step_and_touches_only_the_changed_span() {
    use crate::{Search, SearchOptions};
    let mut editor = Editor::new("a kůň\nb kůň\nc");
    let search = Search::new("kůň", SearchOptions::default())
        .unwrap()
        .unwrap();
    editor.drain_line_edits();
    assert_eq!(editor.replace_all(&search, "pes"), 2);
    assert_eq!(editor.text(), "a pes\nb pes\nc");
    // První změněný řádek je 0, poslední 1: řádek `c` se nepřekládá.
    let edits = editor.drain_line_edits();
    assert_eq!(edits.len(), 1);
    assert_eq!((edits[0].first_line, edits[0].removed_lines), (0, 2));
    assert!(editor.undo());
    assert_eq!(editor.text(), "a kůň\nb kůň\nc");
    assert!(!editor.undo());
}

#[test]
fn replace_all_with_nothing_to_do_changes_nothing() {
    use crate::{Search, SearchOptions};
    let mut editor = Editor::new("abc");
    let rev = editor.revision();
    let none = Search::new("x", SearchOptions::default()).unwrap().unwrap();
    assert_eq!(editor.replace_all(&none, "y"), 0);
    let same = Search::new("b", SearchOptions::default()).unwrap().unwrap();
    assert_eq!(editor.replace_all(&same, "b"), 1);
    assert_eq!(editor.revision(), rev);
}

#[test]
fn replace_range_replaces_one_match() {
    let mut editor = Editor::new("jedna dva");
    editor.replace_range(0..5, "1");
    assert_eq!(editor.text(), "1 dva");
    assert_eq!(editor.selection().head, 1);
}

fn sel(editor: &Editor) -> Vec<(usize, usize)> {
    editor
        .selections()
        .into_iter()
        .map(|s| (s.anchor, s.head))
        .collect()
}

#[test]
fn shift_left_over_a_selection_shrinks_from_the_head() {
    let mut editor = Editor::new("abcdef");
    editor.set_selection(1, 4);
    editor.move_cursor(Movement::Left, true);
    assert_eq!((editor.selection().anchor, editor.selection().head), (1, 3));
}

#[test]
fn typing_with_several_cursors_edits_all_places_with_one_undo() {
    let mut editor = Editor::new("a\nb\nc");
    editor.set_selection(1, 1);
    editor.add_cursor(3);
    editor.add_cursor(5);
    assert_eq!(sel(&editor), [(1, 1), (3, 3), (5, 5)]);
    editor.insert("!");
    assert_eq!(editor.text(), "a!\nb!\nc!");
    assert_eq!(sel(&editor), [(2, 2), (5, 5), (8, 8)]);
    editor.backspace();
    assert_eq!(editor.text(), "a\nb\nc");
    editor.undo();
    assert_eq!(editor.text(), "a!\nb!\nc!");
    editor.undo();
    assert_eq!(editor.text(), "a\nb\nc");
    // Undo vrátí všechny kurzory, ne jen primární (#213).
    assert_eq!(sel(&editor), [(1, 1), (3, 3), (5, 5)]);
    editor.redo();
    assert_eq!(editor.text(), "a!\nb!\nc!");
}

#[test]
fn deleting_and_moving_with_several_cursors() {
    let mut editor = Editor::new("abc\ndef\nghi");
    editor.set_selection(2, 2);
    editor.add_cursor_vertical(1);
    editor.add_cursor_vertical(1);
    assert_eq!(sel(&editor), [(2, 2), (6, 6), (10, 10)]);
    editor.move_cursor(Movement::Right, false);
    assert_eq!(sel(&editor), [(3, 3), (7, 7), (11, 11)]);
    editor.backspace();
    assert_eq!(editor.text(), "ab\nde\ngh");
    editor.move_cursor(Movement::LineStart, false);
    editor.delete();
    assert_eq!(editor.text(), "b\ne\nh");
}

#[test]
fn cursors_that_meet_are_merged() {
    let mut editor = Editor::new("ab");
    editor.set_selection(0, 0);
    editor.add_cursor(1);
    editor.move_cursor(Movement::Left, false);
    assert_eq!(sel(&editor), [(0, 0)]);
    assert!(!editor.has_multiple_cursors());
}

#[test]
fn select_next_occurrence_selects_the_word_then_each_further_match_and_wraps() {
    let mut editor = Editor::new("pes a pes a pes");
    editor.set_selection(1, 1);
    assert!(editor.select_next_occurrence());
    assert_eq!(sel(&editor), [(0, 3)]);
    assert!(editor.select_next_occurrence());
    assert!(editor.select_next_occurrence());
    assert_eq!(sel(&editor), [(0, 3), (6, 9), (12, 15)]);
    // Všechny výskyty už jsou vybrané.
    assert!(!editor.select_next_occurrence());
    editor.insert("kočka");
    assert_eq!(editor.text(), "kočka a kočka a kočka");
    assert_eq!(editor.selected_text(), None);
}

#[test]
fn copying_joins_all_selections_and_enter_and_paste_work_per_cursor() {
    let mut editor = Editor::new("- a\n- b");
    editor.set_selection(3, 3);
    editor.add_cursor(7);
    editor.insert_newline();
    assert_eq!(editor.text(), "- a\n- \n- b\n- ");
    // Vložení dvou řádků na dva kurzory rozdělí řádky mezi kurzory.
    let mut editor = Editor::new("x\ny");
    editor.set_selection(1, 1);
    editor.add_cursor(3);
    editor.insert("1\n2");
    assert_eq!(editor.text(), "x1\ny2");

    let mut editor = Editor::new("jedna dva tři");
    editor.set_selection(0, 5);
    editor.add_cursor(6);
    editor.set_selection(0, 5);
    assert_eq!(editor.selected_text().as_deref(), Some("jedna"));
}

#[test]
fn cut_removes_every_selection_and_returns_their_text() {
    let mut editor = Editor::new("jedna dva tři");
    editor.set_selection(0, 5);
    editor.extra_for_test(6, 9);
    let cut = editor.delete_selection().unwrap();
    assert_eq!(cut, "jedna\ndva");
    assert_eq!(editor.text(), "  tři");
}

#[test]
fn set_text_is_one_undo_and_keeps_the_cursor_around_the_change() {
    let mut editor = Editor::new("první\nprostřední\nposlední");
    editor.set_selection(2, 2);
    editor.insert("X");
    editor.set_selection(20, 20);
    editor.set_text("prXvní\nnový řádek\nposlední");
    assert_eq!(editor.text(), "prXvní\nnový řádek\nposlední");
    // Kurzor v posledním řádku se posune o rozdíl délky, zůstane ve slově „poslední“.
    assert_eq!(
        editor.selection().head,
        20 + "nový řádek".chars().count() - "prostřední".chars().count()
    );
    assert!(editor.undo());
    assert_eq!(editor.text(), "prXvní\nprostřední\nposlední");
    assert!(editor.undo());
    assert_eq!(editor.text(), "první\nprostřední\nposlední");
}

#[test]
fn undo_and_redo_bring_back_all_cursors() {
    let mut editor = Editor::new("a\nb\nc");
    editor.set_selection(1, 1);
    editor.add_cursor(3);
    editor.add_cursor(5);
    editor.insert("X");
    assert_eq!(editor.text(), "aX\nbX\ncX");
    assert_eq!(editor.selections().len(), 3);
    assert!(editor.undo());
    assert_eq!(editor.text(), "a\nb\nc");
    assert_eq!(editor.selections().len(), 3, "{:?}", editor.selections());
    editor.insert("Y");
    assert_eq!(editor.text(), "aY\nbY\ncY");
    assert!(editor.undo());
    assert!(editor.redo());
    assert_eq!(editor.selections().len(), 3);
}

#[test]
fn undo_history_has_a_limit() {
    let mut editor = Editor::new("");
    for _ in 0..1100 {
        editor.insert("ab");
    }
    let mut undos = 0;
    while editor.undo() {
        undos += 1;
    }
    assert_eq!(undos, 1000);
    // Nejstarší úpravy se zapomněly, text zůstal po nich.
    assert_eq!(editor.text().len(), 200);
}
