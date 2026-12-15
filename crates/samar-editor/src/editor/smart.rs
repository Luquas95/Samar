//! Chytré psaní Markdownu: pokračování seznamů a citací, odsazení, párování závorek
//! a uvozovek a obalení výběru.

use super::multi::Edit;
use super::{EditKind, Editor, Selection};

/// Přípona, kterou řádek seznamu nebo citace začíná.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Prefix {
    /// Počet znaků prefixu (odsazení, citace, odrážka, zaškrtávátko).
    pub chars: usize,
    /// Text, kterým začíná další řádek (u číslovaných seznamů s číslem o jedna vyšším).
    pub next: String,
    /// Počet znaků odsazení na začátku řádku.
    pub indent: usize,
    /// Řádek má odrážku, číslo nebo citaci (jen odsazení se nepočítá).
    pub marked: bool,
}

/// Rozpozná odsazení, citace (`> `), odrážku (`-`, `*`, `+`, `1.`, `1)`) a zaškrtávátko (`[ ]`).
pub(super) fn parse_prefix(line: &str) -> Prefix {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut next = String::new();
    while chars.get(i).is_some_and(|c| *c == ' ' || *c == '\t') {
        next.push(chars[i]);
        i += 1;
    }
    let indent = i;
    let mut marked = false;

    // Citace, i vnořené: `> > `.
    while chars.get(i) == Some(&'>') {
        marked = true;
        i += 1;
        next.push_str("> ");
        if chars.get(i) == Some(&' ') {
            i += 1;
        }
    }
    // Odsazení uvnitř citace.
    while marked && chars.get(i).is_some_and(|c| *c == ' ' || *c == '\t') {
        next.push(chars[i]);
        i += 1;
    }

    let bullet = matches!(chars.get(i), Some('-' | '*' | '+')) && chars.get(i + 1) == Some(&' ');
    if bullet {
        marked = true;
        next.push(chars[i]);
        next.push(' ');
        i += 2;
    } else {
        let digits = chars[i.min(chars.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let delimiter = chars.get(i + digits);
        if (1..=9).contains(&digits)
            && matches!(delimiter, Some('.' | ')'))
            && chars.get(i + digits + 1) == Some(&' ')
        {
            let number: String = chars[i..i + digits].iter().collect();
            let value: u64 = number.parse().unwrap_or(0);
            marked = true;
            next.push_str(&format!("{}{} ", value + 1, chars[i + digits]));
            i += digits + 2;
        }
    }
    if marked && matches!(chars.get(i..i + 4), Some(['[', ' ' | 'x' | 'X', ']', ' '])) {
        next.push_str("[ ] ");
        i += 4;
    }
    Prefix {
        chars: i,
        next,
        indent,
        marked,
    }
}

/// Dvojice znaků pro párování.
fn closer(opener: char) -> Option<char> {
    match opener {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '`' => Some('`'),
        _ => None,
    }
}

/// Znaky, které obalí výběr: `**tučně**`, `==zvýraznění==`, `` `kód` ``, `~~přeškrtnuté~~`.
fn wraps(c: char) -> Option<(char, char)> {
    match c {
        '*' | '_' | '=' | '~' | '`' | '"' | '\'' => Some((c, c)),
        '(' => Some(('(', ')')),
        '[' => Some(('[', ']')),
        '{' => Some(('{', '}')),
        _ => None,
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Editor {
    /// Enter: pokračuje odrážku, číslování, zaškrtávátko a citaci předchozího řádku. Na prázdné
    /// položce seznam ukončí (u odsazené položky ji nejdřív o úroveň vrátí).
    pub fn insert_newline(&mut self) {
        if self.has_multiple_cursors() {
            self.newline_each();
            return;
        }
        let edit = self.newline_edit(self.selection);
        let after = Selection::caret(edit.range.start + edit.caret);
        let new_item = edit.text.starts_with('\n');
        self.replace_with(edit.range, &edit.text, EditKind::Other, after);
        if new_item {
            let line = self.buffer.line_of(self.selection.head);
            self.renumber_after(line);
        }
    }

    /// Úprava, kterou Enter udělá na výběru `selection`.
    pub(super) fn newline_edit(&self, selection: Selection) -> Edit {
        let start = selection.start();
        let line = self.buffer.line_of(start);
        let line_start = self.buffer.line_start(line);
        let text = self.buffer.line_text(line);
        let column = start - line_start;
        let prefix = parse_prefix(&text);
        let line_len = self.buffer.line_len_chars(line);

        if selection.is_empty() && prefix.marked && prefix.chars == line_len && column == line_len {
            // Prázdná položka: Enter ji ukončí (odsazenou jen o úroveň vrátí).
            return if prefix.indent > 0 {
                let removed = outdent_chars(&text, self.indent_spaces.max(4));
                Edit {
                    range: line_start..line_start + removed,
                    text: String::new(),
                    caret: line_len - removed,
                }
            } else {
                Edit {
                    range: line_start..line_start + line_len,
                    text: String::new(),
                    caret: 0,
                }
            };
        }
        let continuation = if column >= prefix.chars {
            prefix.next.as_str()
        } else {
            ""
        };
        Edit::replace(selection.range(), format!("\n{continuation}"))
    }

    /// Tab: na řádku seznamu nebo při výběru přes víc řádků odsadí řádky, jinak vloží tabulátor.
    pub fn indent(&mut self) {
        let unit = self.indent_unit();
        if self.has_multiple_cursors() {
            self.insert(&unit);
            return;
        }
        let selection = self.selection;
        let first = self.buffer.line_of(selection.start());
        let last = self.buffer.line_of(selection.end());
        let in_list = parse_prefix(&self.buffer.line_text(first)).marked;
        if first == last && !in_list {
            self.insert(&unit);
            return;
        }
        self.shift_lines(first, last, true);
    }

    /// Shift+Tab: odsazení řádků o úroveň zpět.
    pub fn outdent(&mut self) {
        if self.has_multiple_cursors() {
            return;
        }
        let selection = self.selection;
        let first = self.buffer.line_of(selection.start());
        let last = self.buffer.line_of(selection.end());
        self.shift_lines(first, last, false);
    }

    /// Přidá, nebo ubere úroveň odsazení na řádcích `first..=last` jednou úpravou (jedno undo).
    fn shift_lines(&mut self, first: usize, last: usize, add: bool) {
        let begin = self.buffer.line_start(first);
        let end = self.buffer.line_start(last) + self.buffer.line_len_chars(last);
        let unit = self.indent_unit();
        let unit_chars = unit.chars().count();
        let mut out = String::new();
        // Změna délky každého řádku (+ přidané odsazení, záporně odebrané mezery nebo tabulátor).
        let mut deltas: Vec<isize> = Vec::new();
        for line in first..=last {
            let text = self.buffer.line_text(line);
            if line > first {
                out.push('\n');
            }
            if add {
                let added = if text.is_empty() { 0 } else { unit_chars };
                if added > 0 {
                    out.push_str(&unit);
                }
                deltas.push(added as isize);
                out.push_str(&text);
            } else {
                let removed = outdent_chars(&text, unit_chars.max(4));
                deltas.push(-(removed as isize));
                out.extend(text.chars().skip(removed));
            }
        }
        let adjust = |index: usize| -> usize {
            if index < begin {
                return index;
            }
            let line = self.buffer.line_of(index).clamp(first, last);
            let mut shift: isize = deltas[..line - first].iter().sum();
            let own = deltas[line - first];
            if own >= 0 {
                shift += own;
            } else {
                // Kurzor v odebraném odsazení skončí na začátku řádku.
                let column = index - self.buffer.line_start(line);
                shift -= column.min(own.unsigned_abs()) as isize;
            }
            usize::try_from(index as isize + shift)
                .unwrap_or(begin)
                .max(begin)
        };
        let after = Selection {
            anchor: adjust(self.selection.anchor),
            head: adjust(self.selection.head),
        };
        if out == self.buffer.slice(begin..end) {
            return;
        }
        self.replace_with(begin..end, &out, EditKind::Other, after);
    }

    /// Zapsání jednoho znaku s chytrým chováním: obalení výběru, párování, přeskočení
    /// uzavírajícího znaku. Ostatní psaní jde přes [`Editor::insert`].
    pub fn type_char(&mut self, c: char) {
        if self.has_multiple_cursors() {
            self.insert(&c.to_string());
            return;
        }
        let selection = self.selection;
        if !selection.is_empty() {
            if let Some((open, close)) = wraps(c) {
                self.wrap_selection(open, close);
                return;
            }
        } else {
            let head = selection.head;
            let next = self.buffer.char_at(head);
            let previous = head.checked_sub(1).and_then(|i| self.buffer.char_at(i));
            // Uzavírající znak, který už je za kurzorem, se jen přeskočí.
            if next == Some(c) && matches!(c, ')' | ']' | '}' | '"' | '`') {
                self.move_cursor(crate::Movement::Right, false);
                return;
            }
            if let Some(close) = closer(c) {
                let quote = matches!(c, '"' | '`');
                let in_word = previous.is_some_and(is_word) && quote;
                let before_word = next.is_some_and(is_word);
                if !in_word && !before_word {
                    let text = format!("{c}{close}");
                    let caret = Selection::caret(head + 1);
                    self.replace_with(head..head, &text, EditKind::Other, caret);
                    return;
                }
            }
        }
        self.insert(&c.to_string());
    }

    /// Obalí výběr `open`…`close`; výběr zůstane na původním textu, takže druhé stisknutí
    /// `*` udělá `**tučně**`.
    fn wrap_selection(&mut self, open: char, close: char) {
        let range = self.selection.range();
        let text = self.buffer.slice(range.clone());
        let wrapped = format!("{open}{text}{close}");
        let length = text.chars().count();
        let after = if self.selection.anchor <= self.selection.head {
            Selection {
                anchor: range.start + 1,
                head: range.start + 1 + length,
            }
        } else {
            Selection {
                anchor: range.start + 1 + length,
                head: range.start + 1,
            }
        };
        self.replace_with(range, &wrapped, EditKind::Other, after);
    }

    /// Ctrl+K: vloží blok kódu. S výběrem obalí ohradami vybrané řádky (výběr zůstane na
    /// původním textu); bez výběru vloží prázdný blok na prázdný řádek, jinak pod aktuální řádek,
    /// a kurzor dá dovnitř. Je to jedno undo.
    pub fn insert_code_block(&mut self) {
        const FENCE: &str = "```";
        let range = self.selection.range();
        let first = self.buffer.line_of(range.start);
        let mut last = self.buffer.line_of(range.end);
        // Výběr končící na začátku řádku (po Shift+↓) ten řádek nezahrnuje.
        if range.start < range.end && last > first && range.end == self.buffer.line_start(last) {
            last -= 1;
        }
        let start = self.buffer.line_start(first);
        let end = self.buffer.line_start(last) + self.buffer.line_len_chars(last);
        let text = self.buffer.slice(start..end);
        let fence = FENCE.chars().count();

        if range.start < range.end {
            let length = text.chars().count();
            let (anchor, head) = (start + fence + 1, start + fence + 1 + length);
            let after = if self.selection.anchor <= self.selection.head {
                Selection { anchor, head }
            } else {
                Selection {
                    anchor: head,
                    head: anchor,
                }
            };
            let wrapped = format!("{FENCE}\n{text}\n{FENCE}");
            self.replace_with(start..end, &wrapped, EditKind::Other, after);
        } else if text.trim().is_empty() {
            let block = format!("{FENCE}\n\n{FENCE}");
            let caret = Selection::caret(start + fence + 1);
            self.replace_with(start..end, &block, EditKind::Other, caret);
        } else {
            let block = format!("\n{FENCE}\n\n{FENCE}");
            let caret = Selection::caret(end + 1 + fence + 1);
            self.replace_with(end..end, &block, EditKind::Other, caret);
        }
    }

    /// Backspace mezi prázdnou dvojicí (`(|)`, `""`…) smaže obě. Vrací, zda se tak stalo.
    pub(super) fn delete_empty_pair(&mut self) -> bool {
        let head = self.selection.head;
        let Some(previous) = head.checked_sub(1).and_then(|i| self.buffer.char_at(i)) else {
            return false;
        };
        let Some(close) = closer(previous) else {
            return false;
        };
        if self.buffer.char_at(head) != Some(close) {
            return false;
        }
        self.replace(head - 1..head + 1, "", EditKind::Other);
        true
    }
}

/// Kolik znaků odsazení se při zmenšení odebere: jeden tabulátor, nebo nejvýše čtyři mezery.
fn outdent_chars(line: &str, spaces: usize) -> usize {
    match line.chars().next() {
        Some('\t') => 1,
        Some(' ') => line.chars().take(spaces).take_while(|c| *c == ' ').count(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str, at: usize) -> Editor {
        let mut editor = Editor::new(text);
        editor.set_selection(at, at);
        editor
    }

    fn end(text: &str) -> Editor {
        editor(text, text.chars().count())
    }

    #[test]
    fn tab_inserts_spaces_when_asked() {
        let mut editor = editor("text", 0);
        editor.set_indent_spaces(2);
        editor.indent();
        assert_eq!(editor.text(), "  text");
        let mut editor = editor_list();
        editor.set_indent_spaces(4);
        editor.indent();
        assert_eq!(editor.text(), "    - a");
        editor.outdent();
        assert_eq!(editor.text(), "- a");
    }

    fn editor_list() -> Editor {
        editor("- a", 3)
    }

    #[test]
    fn code_block_on_an_empty_line_puts_the_cursor_inside() {
        let mut e = end("text\n\n");
        e.insert_code_block();
        assert_eq!(e.text(), "text\n\n```\n\n```");
        assert_eq!(e.selection(), Selection::caret(10));
        assert_eq!(e.buffer().position(10).line, 3);
    }

    #[test]
    fn code_block_without_a_selection_goes_below_a_non_empty_line() {
        let mut e = editor("první\ndruhý", 2);
        e.insert_code_block();
        assert_eq!(e.text(), "první\n```\n\n```\ndruhý");
        assert_eq!(e.selection(), Selection::caret(10));
    }

    #[test]
    fn code_block_wraps_the_selected_lines_and_keeps_the_selection() {
        let mut e = Editor::new("a\nb c\nd");
        e.set_selection(3, 4);
        e.insert_code_block();
        assert_eq!(e.text(), "a\n```\nb c\n```\nd");
        assert_eq!(e.selected_text().as_deref(), Some("b c"));
        let mut e = Editor::new("a\nb\nc");
        e.set_selection(0, 3);
        e.insert_code_block();
        assert_eq!(e.text(), "```\na\nb\n```\nc");
    }

    #[test]
    fn selection_ending_at_a_line_start_does_not_include_that_line() {
        let mut e = Editor::new("a\nb\nc");
        e.set_selection(0, 2);
        e.insert_code_block();
        assert_eq!(e.text(), "```\na\n```\nb\nc");
    }

    #[test]
    fn code_block_is_one_undo() {
        let mut e = Editor::new("a\nb");
        e.set_selection(0, 3);
        e.insert_code_block();
        e.undo();
        assert_eq!(e.text(), "a\nb");
        assert_eq!(e.selection(), Selection { anchor: 0, head: 3 });
    }

    #[test]
    fn parses_markers_tasks_numbers_and_quotes() {
        let p = parse_prefix("  - [x] hotovo");
        assert_eq!((p.chars, p.indent, p.marked), (8, 2, true));
        assert_eq!(p.next, "  - [ ] ");
        assert_eq!(parse_prefix("9. a").next, "10. ");
        assert_eq!(parse_prefix("3) a").next, "4) ");
        assert_eq!(parse_prefix("> > text").next, "> > ");
        assert_eq!(parse_prefix("> - a").next, "> - ");
        let plain = parse_prefix("  text");
        assert!(!plain.marked);
        assert_eq!(plain.next, "  ");
        assert!(!parse_prefix("**tučně**").marked);
        assert!(!parse_prefix("1.5 text").marked);
        assert!(!parse_prefix("-bez mezery").marked);
    }

    #[test]
    fn enter_continues_lists_numbers_tasks_and_quotes() {
        let mut e = end("- jedna");
        e.insert_newline();
        assert_eq!(e.text(), "- jedna\n- ");
        let mut e = end("1. a");
        e.insert_newline();
        assert_eq!(e.text(), "1. a\n2. ");
        let mut e = end("- [x] hotovo");
        e.insert_newline();
        assert_eq!(e.text(), "- [x] hotovo\n- [ ] ");
        let mut e = end("> citace");
        e.insert_newline();
        assert_eq!(e.text(), "> citace\n> ");
        let mut e = end("\t* vnořené");
        e.insert_newline();
        assert_eq!(e.text(), "\t* vnořené\n\t* ");
    }

    #[test]
    fn enter_in_the_middle_splits_the_item_and_before_the_marker_is_plain() {
        let mut e = editor("- ab", 3);
        e.insert_newline();
        assert_eq!(e.text(), "- a\n- b");
        let mut e = editor("- ab", 1);
        e.insert_newline();
        assert_eq!(e.text(), "-\n ab");
    }

    #[test]
    fn enter_on_an_empty_item_ends_the_list_or_outdents_it() {
        let mut e = end("- a\n- ");
        e.insert_newline();
        assert_eq!(e.text(), "- a\n");
        assert_eq!(e.selection().head, 4);
        let mut e = end("- a\n\t- ");
        e.insert_newline();
        assert_eq!(e.text(), "- a\n- ");
        assert_eq!(e.selection().head, 6);
        let mut e = end("> a\n> ");
        e.insert_newline();
        assert_eq!(e.text(), "> a\n");
    }

    #[test]
    fn enter_replaces_a_selection_and_is_one_undo_step() {
        let mut e = Editor::new("- ahoj světe");
        e.set_selection(6, 7);
        e.insert_newline();
        assert_eq!(e.text(), "- ahoj\n- světe");
        e.undo();
        assert_eq!(e.text(), "- ahoj světe");
    }

    #[test]
    fn plain_enter_keeps_the_indentation() {
        let mut e = end("    kód");
        e.insert_newline();
        assert_eq!(e.text(), "    kód\n    ");
        let mut e = end("text");
        e.insert_newline();
        assert_eq!(e.text(), "text\n");
    }

    #[test]
    fn tab_indents_list_items_and_multi_line_selections_otherwise_inserts_a_tab() {
        let mut e = end("- a");
        e.indent();
        assert_eq!(e.text(), "\t- a");
        assert_eq!(e.selection().head, 4);

        let mut e = end("text");
        e.indent();
        assert_eq!(e.text(), "text\t");

        let mut e = Editor::new("a\n\nb");
        e.select_all();
        e.indent();
        assert_eq!(e.text(), "\ta\n\n\tb");
        e.undo();
        assert_eq!(e.text(), "a\n\nb");
    }

    #[test]
    fn shift_tab_removes_one_level_of_tabs_or_spaces() {
        let mut e = end("\t\t- a");
        e.outdent();
        assert_eq!(e.text(), "\t- a");
        assert_eq!(e.selection().head, 4);
        let mut e = end("      x");
        e.outdent();
        assert_eq!(e.text(), "  x");
        let mut e = end("bez");
        e.outdent();
        assert_eq!(e.text(), "bez");
    }

    #[test]
    fn typing_an_opener_inserts_the_pair_and_the_closer_is_skipped() {
        let mut e = Editor::new("");
        e.type_char('(');
        assert_eq!(e.text(), "()");
        assert_eq!(e.selection().head, 1);
        e.type_char(')');
        assert_eq!(e.text(), "()");
        assert_eq!(e.selection().head, 2);

        let mut e = Editor::new("");
        e.type_char('[');
        e.type_char('[');
        assert_eq!(e.text(), "[[]]");
        assert_eq!(e.selection().head, 2);
    }

    #[test]
    fn pairs_are_not_inserted_in_words_and_apostrophes_stay_single() {
        let mut e = end("word");
        e.type_char('"');
        assert_eq!(e.text(), "word\"");
        let mut e = editor("slovo", 0);
        e.type_char('(');
        assert_eq!(e.text(), "(slovo");
        let mut e = Editor::new("");
        e.type_char('\'');
        assert_eq!(e.text(), "'");
    }

    #[test]
    fn selection_is_wrapped_and_stays_selected_so_double_star_makes_bold() {
        let mut e = Editor::new("text");
        e.select_all();
        e.type_char('*');
        assert_eq!(e.text(), "*text*");
        assert_eq!(e.selection().range(), 1..5);
        e.type_char('*');
        assert_eq!(e.text(), "**text**");
        assert_eq!(e.selection().range(), 2..6);
        e.undo();
        assert_eq!(e.text(), "*text*");

        let mut e = Editor::new("a");
        e.select_all();
        e.type_char('=');
        e.type_char('=');
        assert_eq!(e.text(), "==a==");
        let mut e = Editor::new("kód");
        e.select_all();
        e.type_char('`');
        assert_eq!(e.text(), "`kód`");
        let mut e = Editor::new("odkaz");
        e.select_all();
        e.type_char('[');
        e.type_char('[');
        assert_eq!(e.text(), "[[odkaz]]");
    }

    #[test]
    fn backspace_inside_an_empty_pair_deletes_both() {
        let mut e = Editor::new("");
        e.type_char('(');
        e.backspace();
        assert_eq!(e.text(), "");
        let mut e = editor("(a)", 1);
        e.backspace();
        assert_eq!(e.text(), "a)");
    }

    #[test]
    fn ordinary_characters_and_non_empty_selection_without_wrap_char_are_plain_inserts() {
        let mut e = Editor::new("abc");
        e.select_all();
        e.type_char('x');
        assert_eq!(e.text(), "x");
        let mut e = Editor::new("");
        e.type_char('a');
        assert_eq!(e.text(), "a");
    }
}
