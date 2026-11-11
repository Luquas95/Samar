use super::*;

fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

#[test]
fn row_with_outer_pipes_has_cells_without_spaces() {
    let line = "| a  | **b** |";
    let parsed = table_line(line).expect("řádek tabulky");
    assert_eq!(parsed.pipes, vec![0, 5, 13]);
    let contents: Vec<&str> = parsed
        .cells
        .iter()
        .map(|c| &line[c.content.clone()])
        .collect();
    assert_eq!(contents, vec!["a", "**b**"]);
    assert!(!parsed.is_delimiter());
}

#[test]
fn row_without_outer_pipes_and_escaped_pipe() {
    let line = "`a \\| b` | c";
    let parsed = table_line(line).expect("řádek tabulky");
    assert_eq!(parsed.pipes, vec![9]);
    let contents: Vec<&str> = parsed
        .cells
        .iter()
        .map(|c| &line[c.content.clone()])
        .collect();
    assert_eq!(contents, vec!["`a \\| b`", "c"]);
    assert_eq!(parsed.escapes, vec![3]);
}

#[test]
fn delimiter_row_reads_alignment() {
    let parsed = table_line("|:---|:--:|---:|---|").expect("oddělovač");
    assert_eq!(
        parsed.delimiter,
        Some(vec![Align::Left, Align::Center, Align::Right, Align::None])
    );
    assert!(table_line("| a | -- |").expect("řádek").delimiter.is_none());
}

#[test]
fn not_a_table_line() {
    assert_eq!(table_line("obyčejný text"), None);
    assert_eq!(table_line("    | kód |"), None);
    assert_eq!(table_line("> | citace |"), None);
    assert_eq!(table_line("|"), None);
    assert_eq!(table_line("a \\| b"), None);
    assert_eq!(table_line("viz [[Poznámka|alias]]"), None);
}

#[test]
fn empty_cell_content_sits_after_the_first_space() {
    let line = "| a |   |";
    let parsed = table_line(line).expect("řádek");
    assert_eq!(parsed.cells[1].content, 6..6);
}

#[test]
fn format_aligns_columns_by_display_width() {
    let table = lines("|Název|Cena|\n|:-|-:|\n|kůň|5|\n|dlouhý název|1 234,50|");
    let edit = edit_table(&table, 0, 1, TableOp::Format).expect("tabulka");
    assert_eq!(
        edit.lines,
        vec![
            "| Název        |     Cena |",
            "| :----------- | -------: |",
            "| kůň          |        5 |",
            "| dlouhý název | 1 234,50 |",
        ]
    );
    assert_eq!((edit.line, edit.selection), (0, 2..2));
}

#[test]
fn format_pads_short_rows_and_keeps_extra_cells() {
    let table = lines("| a | b |\n|---|---|\n| 1 |\n| 1 | 2 | 3 |");
    let edit = edit_table(&table, 2, 3, TableOp::Format).expect("tabulka");
    assert_eq!(
        edit.lines,
        vec![
            "| a   | b   |     |",
            "| --- | --- | --- |",
            "| 1   |     |     |",
            "| 1   | 2   | 3   |",
        ]
    );
}

#[test]
fn center_alignment_splits_padding() {
    let table = lines("| x | y |\n|:-:|---|\n| a | b |");
    let edit = edit_table(&table, 0, 2, TableOp::Format).expect("tabulka");
    assert_eq!(edit.lines[1], "| :-: | --- |");
    assert_eq!(edit.lines[2], "|  a  | b   |");
}

#[test]
fn tab_selects_next_cell_and_wraps_to_next_row() {
    let table = lines("| a | bb |\n|---|---|\n| c | d |");
    let edit = edit_table(&table, 0, 2, TableOp::NextCell).expect("tabulka");
    assert_eq!(edit.line, 0);
    assert_eq!(&edit.lines[0][edit.selection.clone()], "bb");
    let edit = edit_table(&table, 0, 7, TableOp::NextCell).expect("tabulka");
    assert_eq!(edit.line, 2);
    assert_eq!(&edit.lines[2][edit.selection.clone()], "c");
}

#[test]
fn tab_in_the_last_cell_adds_a_row() {
    let table = lines("| a | b |\n|---|---|\n| c | d |");
    let edit = edit_table(&table, 2, 7, TableOp::NextCell).expect("tabulka");
    assert_eq!(edit.lines.len(), 4);
    assert_eq!(edit.lines[3], "|     |     |");
    assert_eq!((edit.line, edit.selection), (3, 2..2));
}

#[test]
fn shift_tab_goes_back_and_stops_at_the_first_cell() {
    let table = lines("| a | b |\n|---|---|\n| c | d |");
    let edit = edit_table(&table, 2, 2, TableOp::PreviousCell).expect("tabulka");
    assert_eq!(edit.line, 0);
    assert_eq!(&edit.lines[0][edit.selection.clone()], "b");
    let edit = edit_table(&table, 0, 2, TableOp::PreviousCell).expect("tabulka");
    assert_eq!((edit.line, edit.selection), (0, 2..3));
}

#[test]
fn enter_moves_down_in_the_same_column_and_adds_a_row_at_the_end() {
    let table = lines("| a | b |\n|---|---|\n| c | dd |");
    let edit = edit_table(&table, 0, 6, TableOp::NextRow).expect("tabulka");
    assert_eq!(edit.line, 2);
    assert_eq!(&edit.lines[2][..edit.selection.start], "| c   | dd");
    let edit = edit_table(&table, 2, 6, TableOp::NextRow).expect("tabulka");
    assert_eq!(edit.lines.len(), 4);
    assert_eq!(edit.line, 3);
}

#[test]
fn rows_and_columns_can_be_inserted_deleted_and_moved() {
    let table = lines("| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |");
    let edit = edit_table(&table, 2, 2, TableOp::InsertRowAbove).expect("tabulka");
    assert_eq!(edit.lines[2], "|     |     |");
    assert_eq!(edit.line, 2);

    let edit = edit_table(&table, 0, 2, TableOp::InsertRowAbove).expect("tabulka");
    assert_eq!(
        edit.lines[2], "|     |     |",
        "nad záhlaví nejde, přibude pod ním"
    );

    let edit = edit_table(&table, 2, 2, TableOp::DeleteRow).expect("tabulka");
    assert_eq!(
        edit.lines,
        vec!["| a   | b   |", "| --- | --- |", "| 3   | 4   |"]
    );
    assert_eq!(edit_table(&table, 0, 2, TableOp::DeleteRow), None);

    let edit = edit_table(&table, 2, 2, TableOp::InsertColumnRight).expect("tabulka");
    assert_eq!(edit.lines[0], "| a   |     | b   |");
    assert_eq!((edit.line, edit.selection), (2, 8..8));

    let edit = edit_table(&table, 2, 6, TableOp::DeleteColumn).expect("tabulka");
    assert_eq!(edit.lines[2], "| 1   |");

    let edit = edit_table(&table, 3, 2, TableOp::MoveRowUp).expect("tabulka");
    assert_eq!(edit.lines[2], "| 3   | 4   |");
    assert_eq!(edit_table(&table, 2, 2, TableOp::MoveRowUp), None);

    let edit = edit_table(&table, 2, 2, TableOp::MoveColumnRight).expect("tabulka");
    assert_eq!(edit.lines[0], "| b   | a   |");
    assert_eq!(edit_table(&table, 2, 2, TableOp::MoveColumnLeft), None);
}

#[test]
fn align_column_rewrites_the_delimiter() {
    let table = lines("| a | b |\n|---|---|\n| 1 | 2 |");
    let edit = edit_table(&table, 2, 6, TableOp::Align(Align::Right)).expect("tabulka");
    assert_eq!(edit.lines[1], "| --- | --: |");
    assert_eq!(edit.lines[2], "| 1   |   2 |");
}

#[test]
fn new_table_is_empty_and_formatted() {
    assert_eq!(
        new_table(2, 1),
        "|     |     |\n| --- | --- |\n|     |     |"
    );
}

#[test]
fn clipboard_from_a_spreadsheet_becomes_a_table() {
    let text = "Název\tCena\r\nkůň\t5\r\n\"dva\nřádky\"\ta|b\r\n";
    assert_eq!(
        table_from_clipboard(text).expect("tabulka"),
        "| Název        | Cena |\n| ------------ | ---- |\n| kůň          | 5    |\n| dva<br>řádky | a\\|b |"
    );
}

#[test]
fn plain_text_from_the_clipboard_stays_text() {
    assert_eq!(table_from_clipboard("jeden řádek\tbez dalších"), None);
    assert_eq!(table_from_clipboard("a\tb\nc"), None);
    assert_eq!(table_from_clipboard("bez\ntabulátorů"), None);
    assert_eq!(table_from_clipboard("\"neuzavřená\tb\nc\td"), None);
}

#[test]
fn formula_line_is_recognized() {
    assert_eq!(formula_line("<!-- TBLFM: $3=$1*$2 -->"), Some("$3=$1*$2"));
    assert_eq!(formula_line("<!-- komentář -->"), None);
}

#[test]
fn column_formula_and_totals() {
    let table = lines(
        "| Kus | Cena | Celkem |\n|---|---|---|\n| 2 | 10 | |\n| 3 | 1,5 | |\n| Součet | | |",
    );
    let out = evaluate_formulas(&table, "$3=$1*$2 :: @>$3=sum(@2..@-1)").expect("vzorce");
    assert_eq!(out[2], "| 2      | 10   | 20     |");
    assert_eq!(out[3], "| 3      | 1,5  | 4,5    |");
    assert_eq!(out[4], "| Součet |      | 24,5   |");
}

#[test]
fn functions_ranges_and_precedence() {
    let table = lines("| a | b | c | d |\n|---|---|---|---|\n| 1 | 2 | 4 | |\n| 9 | x | | |");
    let out = evaluate_formulas(
        &table,
        "@2$4=mean($1..$3) + 2^3*-1 :: @3$4=count(@2$1..@3$3)",
    )
    .expect("vzorce");
    assert!(out[2].ends_with("| -5.666667 |"), "{}", out[2]);
    assert!(out[3].ends_with("| 4         |"), "{}", out[3]);
    let out = evaluate_formulas(&table, "@3$3=round(max(@2..@3$1) / 7, 2)").expect("vzorce");
    assert!(out[3].contains("| 1.29 |"), "{}", out[3]);
}

#[test]
fn formula_errors_are_reported() {
    let table = lines("| a |\n|---|\n| 1 |");
    assert!(evaluate_formulas(&table, "$1").is_err());
    assert!(evaluate_formulas(&table, "$1=foo(1)").is_err());
    assert!(evaluate_formulas(&table, "$1=@9").is_err());
    assert!(evaluate_formulas(&table, "$1=$1..$1").is_err());
    assert!(evaluate_formulas(&table, "$1=(1").is_err());
    // Hluboké vnoření je chyba, ne přetečení zásobníku.
    let deep = format!("$1={}1{}", "(".repeat(100_000), ")".repeat(100_000));
    assert!(evaluate_formulas(&table, &deep).is_err());
    assert!(evaluate_formulas(&table, &format!("$1={}1", "-".repeat(100_000))).is_err());
    assert!(evaluate_formulas(&table, &format!("$1=2{}", "^2".repeat(100_000))).is_err());
    assert!(evaluate_formulas(&table, "$1=((1+2))*-(-3)").is_ok());
}
