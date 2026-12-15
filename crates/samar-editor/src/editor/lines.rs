//! Příkazy nad celými řádky (#214): přesun nahoru a dolů, duplikace, smazání, přepnutí komentáře
//! `%% %%` a přečíslování číslovaného seznamu. Každý příkaz je jedno undo.

use super::{EditKind, Editor, Selection};

/// Značka komentáře Obsidianu.
const COMMENT: &str = "%%";

impl Editor {
    /// Řádky, kterých se týká výběr. Výběr končící na začátku řádku (po Shift+↓) ten řádek
    /// nezahrnuje.
    fn selected_lines(&self) -> (usize, usize) {
        let range = self.selection.range();
        let first = self.buffer.line_of(range.start);
        let mut last = self.buffer.line_of(range.end);
        if range.start < range.end && last > first && range.end == self.buffer.line_start(last) {
            last -= 1;
        }
        (first, last)
    }

    fn line_end(&self, line: usize) -> usize {
        self.buffer.line_start(line) + self.buffer.line_len_chars(line)
    }

    fn lines_text(&self, first: usize, last: usize) -> String {
        self.buffer
            .slice(self.buffer.line_start(first)..self.line_end(last))
    }

    /// Výběr posunutý o `delta` znaků.
    fn shifted(&self, delta: isize) -> Selection {
        let shift = |index: usize| index.saturating_add_signed(delta);
        Selection {
            anchor: shift(self.selection.anchor),
            head: shift(self.selection.head),
        }
    }

    /// Alt+↑ / Alt+↓: přesune řádky výběru o jeden nahoru nebo dolů, výběr jde s nimi.
    pub fn move_lines(&mut self, up: bool) {
        if self.has_multiple_cursors() {
            return;
        }
        let (first, last) = self.selected_lines();
        if (up && first == 0) || (!up && last + 1 >= self.buffer.len_lines()) {
            return;
        }
        let block = self.lines_text(first, last);
        let (start, end, text, delta) = if up {
            let neighbor = self.buffer.line_text(first - 1);
            let shift = neighbor.chars().count() as isize + 1;
            (
                self.buffer.line_start(first - 1),
                self.line_end(last),
                format!("{block}\n{neighbor}"),
                -shift,
            )
        } else {
            let neighbor = self.buffer.line_text(last + 1);
            let shift = neighbor.chars().count() as isize + 1;
            (
                self.buffer.line_start(first),
                self.line_end(last + 1),
                format!("{neighbor}\n{block}"),
                shift,
            )
        };
        let after = self.shifted(delta);
        self.replace_with(start..end, &text, EditKind::Other, after);
    }

    /// Zduplikuje řádky výběru pod ně; kurzor (výběr) přejde na kopii.
    pub fn duplicate_lines(&mut self) {
        if self.has_multiple_cursors() {
            return;
        }
        let (first, last) = self.selected_lines();
        let block = self.lines_text(first, last);
        let end = self.line_end(last);
        let after = self.shifted(block.chars().count() as isize + 1);
        self.replace_with(end..end, &format!("\n{block}"), EditKind::Other, after);
    }

    /// Smaže řádky výběru i s koncem řádku; kurzor zůstane na začátku dalšího řádku.
    pub fn delete_lines(&mut self) {
        if self.has_multiple_cursors() {
            return;
        }
        let (first, last) = self.selected_lines();
        let start = self.buffer.line_start(first);
        let end = self.line_end(last);
        let range = if last + 1 < self.buffer.len_lines() {
            start..end + 1
        } else if first > 0 {
            // Poslední řádek: zmizí i konec řádku před ním.
            start - 1..end
        } else {
            start..end
        };
        let caret = Selection::caret(range.start.min(start));
        let caret = if first > 0 && last + 1 >= self.buffer.len_lines() {
            Selection::caret(self.buffer.line_start(first - 1))
        } else {
            caret
        };
        self.replace_with(range, "", EditKind::Other, caret);
    }

    /// Přepne komentář `%% … %%` na řádcích výběru: jsou-li všechny neprázdné řádky
    /// zakomentované, komentář odebere, jinak každý neprázdný řádek obalí (za odsazením).
    pub fn toggle_comment(&mut self) {
        if self.has_multiple_cursors() {
            return;
        }
        let (first, last) = self.selected_lines();
        let lines: Vec<String> = (first..=last).map(|i| self.buffer.line_text(i)).collect();
        let commented = |line: &str| {
            let body = line.trim();
            body.len() >= 2 * COMMENT.len() && body.starts_with(COMMENT) && body.ends_with(COMMENT)
        };
        let remove = lines.iter().any(|l| !l.trim().is_empty())
            && lines
                .iter()
                .filter(|l| !l.trim().is_empty())
                .all(|l| commented(l));
        let changed: Vec<String> = lines
            .iter()
            .map(|line| {
                if line.trim().is_empty() {
                    return line.clone();
                }
                let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                let body = &line[indent.len()..];
                if remove {
                    let inner = body
                        .trim_end()
                        .strip_prefix(COMMENT)
                        .and_then(|rest| rest.strip_suffix(COMMENT))
                        .unwrap_or(body);
                    let inner = inner.strip_prefix(' ').unwrap_or(inner);
                    let inner = inner.strip_suffix(' ').unwrap_or(inner);
                    format!("{indent}{inner}")
                } else {
                    format!("{indent}{COMMENT} {body} {COMMENT}")
                }
            })
            .collect();
        let start = self.buffer.line_start(first);
        let end = self.line_end(last);
        let text = changed.join("\n");
        let after = if first == last {
            // Kurzor zůstane u stejného textu (posune se o úvodní `%% `).
            let delta = if remove { -3 } else { 3 };
            let new_end = start + text.chars().count();
            let place = |index: usize| index.saturating_add_signed(delta).clamp(start, new_end);
            Selection {
                anchor: place(self.selection.anchor),
                head: place(self.selection.head),
            }
        } else {
            Selection {
                anchor: start,
                head: start + text.chars().count(),
            }
        };
        self.replace_with(start..end, &text, EditKind::Other, after);
    }

    /// Po vložení položky číslovaného seznamu na řádek `line` přečísluje následující položky
    /// téže úrovně (vnořené řádky přeskočí). Změna se připojí k poslední položce undo.
    pub(super) fn renumber_after(&mut self, line: usize) {
        let Some(item) = ordered(&self.buffer.line_text(line)) else {
            return;
        };
        let mut expected = item.number;
        let mut edits: Vec<(usize, String)> = Vec::new();
        for index in line + 1..self.buffer.len_lines() {
            let text = self.buffer.line_text(index);
            let indent = text.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            if text.trim().is_empty() || indent < item.indent {
                break;
            }
            if indent > item.indent {
                continue;
            }
            let Some(next) = ordered(&text) else {
                break;
            };
            expected += 1;
            if next.number != expected {
                let rest: String = text.chars().skip(next.indent + next.digits).collect();
                let lead: String = text.chars().take(next.indent).collect();
                edits.push((index, format!("{lead}{expected}{rest}")));
            }
        }
        let (Some((first, _)), Some((last, _))) = (edits.first(), edits.last()) else {
            return;
        };
        let (first, last) = (*first, *last);
        let mut lines: Vec<String> = (first..=last).map(|i| self.buffer.line_text(i)).collect();
        for (index, text) in &edits {
            lines[index - first] = text.clone();
        }
        let start = self.buffer.line_start(first);
        let end = self.line_end(last);
        let after = self.selection;
        self.replace_with(start..end, &lines.join("\n"), EditKind::Other, after);
        self.history.join_last();
    }
}

/// Druh seznamu pro [`Editor::toggle_list`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    Numbered,
    Task,
}

impl Editor {
    /// Nastaví řádkům výběru nadpis úrovně `level` (1–6); 0 nadpis odebere. Stejná úroveň
    /// jako už je nadpis odebere (přepínač).
    pub fn set_heading(&mut self, level: usize) {
        if self.has_multiple_cursors() {
            return;
        }
        let level = level.min(6);
        let (first, last) = self.selected_lines();
        let lines: Vec<String> = (first..=last).map(|i| self.buffer.line_text(i)).collect();
        let current = |line: &str| {
            let hashes = line.chars().take_while(|c| *c == '#').count();
            let marked =
                (1..=6).contains(&hashes) && matches!(line.chars().nth(hashes), Some(' ') | None);
            if marked { hashes } else { 0 }
        };
        let same = lines.iter().all(|line| current(line) == level);
        let target = if same { 0 } else { level };
        let changed: Vec<String> = lines
            .iter()
            .map(|line| {
                let hashes = current(line);
                let body: String = if hashes > 0 {
                    line.chars()
                        .skip(hashes)
                        .skip_while(|c| *c == ' ')
                        .collect()
                } else {
                    line.clone()
                };
                if target == 0 {
                    body
                } else {
                    format!("{} {body}", "#".repeat(target))
                }
            })
            .collect();
        self.replace_lines(first, last, &changed);
    }

    /// Přepne seznam na řádcích výběru: mají-li všechny neprázdné řádky už tento druh, značku
    /// odebere, jinak ji nastaví (jinou značku seznamu nahradí, odsazení zůstane).
    pub fn toggle_list(&mut self, kind: ListKind) {
        if self.has_multiple_cursors() {
            return;
        }
        let (first, last) = self.selected_lines();
        let lines: Vec<String> = (first..=last).map(|i| self.buffer.line_text(i)).collect();
        let split = |line: &str| -> (String, Option<ListKind>, String) {
            let indent: String = line
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            let rest = &line[indent.len()..];
            for task in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] "] {
                if let Some(body) = rest.strip_prefix(task) {
                    return (indent, Some(ListKind::Task), body.to_owned());
                }
            }
            for bullet in ["- ", "* ", "+ "] {
                if let Some(body) = rest.strip_prefix(bullet) {
                    return (indent, Some(ListKind::Bullet), body.to_owned());
                }
            }
            if let Some(item) = ordered(line) {
                let body: String = line.chars().skip(item.indent + item.digits + 2).collect();
                return (indent, Some(ListKind::Numbered), body);
            }
            (indent, None, rest.to_owned())
        };
        let parts: Vec<_> = lines.iter().map(|line| split(line)).collect();
        let remove = parts
            .iter()
            .filter(|(_, _, body)| !body.trim().is_empty())
            .all(|(_, current, _)| *current == Some(kind));
        let mut number = 0;
        let changed: Vec<String> = parts
            .iter()
            .zip(&lines)
            .map(|((indent, _, body), line)| {
                if body.trim().is_empty() && !remove {
                    return line.clone();
                }
                if remove {
                    return format!("{indent}{body}");
                }
                let marker = match kind {
                    ListKind::Bullet => "- ".to_owned(),
                    ListKind::Task => "- [ ] ".to_owned(),
                    ListKind::Numbered => {
                        number += 1;
                        format!("{number}. ")
                    }
                };
                format!("{indent}{marker}{body}")
            })
            .collect();
        self.replace_lines(first, last, &changed);
    }

    /// Vloží odkaz `[text](url)`: s výběrem ho obalí, s `url` (např. ze schránky) ji doplní.
    /// Kurzor skončí tam, kde se má dál psát (text, nebo adresa).
    pub fn insert_link(&mut self, url: Option<&str>) {
        if self.has_multiple_cursors() {
            return;
        }
        let range = self.selection.range();
        let label = self.buffer.slice(range.clone());
        let url = url.map(str::trim).unwrap_or_default();
        let text = format!("[{label}]({url})");
        let label_len = label.chars().count();
        let caret = if label.is_empty() {
            range.start + 1
        } else if url.is_empty() {
            range.start + label_len + 3
        } else {
            range.start + text.chars().count()
        };
        self.replace_with(range, &text, EditKind::Other, Selection::caret(caret));
    }

    /// Přetažení výběru myší: přesune (s `copy` zkopíruje) vybraný text na pozici `to`, jedno
    /// undo. Puštění uvnitř výběru nic nemění.
    pub fn move_selection_to(&mut self, to: usize, copy: bool) {
        let range = self.selection.range();
        let to = to.min(self.buffer.len_chars());
        if range.is_empty() || (to >= range.start && to <= range.end) {
            return;
        }
        let text = self.buffer.slice(range.clone());
        let len = text.chars().count();
        if copy {
            let after = Selection {
                anchor: to,
                head: to + len,
            };
            self.replace_with(to..to, &text, EditKind::Other, after);
            return;
        }
        let target = if to > range.end { to - len } else { to };
        self.replace_with(
            range.clone(),
            "",
            EditKind::Other,
            Selection::caret(range.start),
        );
        let after = Selection {
            anchor: target,
            head: target + len,
        };
        self.replace_with(target..target, &text, EditKind::Other, after);
        self.history.join_last();
    }

    /// Nahradí řádky `first..=last` texty `lines` jednou úpravou; kurzor zůstane na řádku.
    fn replace_lines(&mut self, first: usize, last: usize, lines: &[String]) {
        let start = self.buffer.line_start(first);
        let end = self.line_end(last);
        let text = lines.join("\n");
        if text == self.buffer.slice(start..end) {
            return;
        }
        let after = if first == last {
            Selection::caret(start + text.chars().count())
        } else {
            Selection {
                anchor: start,
                head: start + text.chars().count(),
            }
        };
        self.replace_with(start..end, &text, EditKind::Other, after);
    }
}

/// Je text adresa, kterou má smysl dát do odkazu (`https://`, `mailto:`, `www.`)?
pub fn looks_like_url(text: &str) -> bool {
    let text = text.trim();
    !text.contains(char::is_whitespace)
        && ["http://", "https://", "mailto:", "www.", "file://"]
            .iter()
            .any(|scheme| text.starts_with(scheme))
}

/// Položka číslovaného seznamu: odsazení (znaky), číslo a počet jeho číslic.
struct Ordered {
    indent: usize,
    number: u64,
    digits: usize,
}

fn ordered(line: &str) -> Option<Ordered> {
    let indent = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
    let rest: String = line.chars().skip(indent).collect();
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if !(1..=9).contains(&digits) {
        return None;
    }
    let mut after = rest.chars().skip(digits);
    if !matches!(after.next(), Some('.' | ')')) || after.next() != Some(' ') {
        return None;
    }
    Some(Ordered {
        indent,
        number: rest[..digits].parse().ok()?,
        digits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, anchor: usize, head: usize) -> Editor {
        let mut editor = Editor::new(text);
        editor.set_selection(anchor, head);
        editor
    }

    #[test]
    fn lines_move_up_and_down_with_the_selection_and_one_undo() {
        let mut editor = at("a\nb\nc", 2, 2);
        editor.move_lines(true);
        assert_eq!(editor.text(), "b\na\nc");
        assert_eq!(editor.selection().head, 0);
        editor.move_lines(true);
        assert_eq!(editor.text(), "b\na\nc");
        editor.move_lines(false);
        editor.move_lines(false);
        assert_eq!(editor.text(), "a\nc\nb");
        assert_eq!(editor.selection().head, 4);
        // Dva řádky výběru naráz.
        let mut editor = at("1\n2\n3\n4", 2, 5);
        editor.move_lines(false);
        assert_eq!(editor.text(), "1\n4\n2\n3");
        assert_eq!(editor.selection().range(), 4..7);
        assert!(editor.undo());
        assert_eq!(editor.text(), "1\n2\n3\n4");
    }

    #[test]
    fn duplicate_and_delete_whole_lines() {
        let mut editor = at("ab\ncd", 1, 1);
        editor.duplicate_lines();
        assert_eq!(editor.text(), "ab\nab\ncd");
        assert_eq!(editor.selection().head, 4);
        editor.delete_lines();
        assert_eq!(editor.text(), "ab\ncd");
        assert_eq!(editor.selection().head, 3);
        editor.delete_lines();
        assert_eq!(editor.text(), "ab");
        editor.delete_lines();
        assert_eq!(editor.text(), "");
    }

    #[test]
    fn comment_is_toggled_per_line_after_the_indentation() {
        let mut editor = at("  text\n\nvíc", 0, 11);
        editor.toggle_comment();
        assert_eq!(editor.text(), "  %% text %%\n\n%% víc %%");
        editor.toggle_comment();
        assert_eq!(editor.text(), "  text\n\nvíc");
        let mut editor = at("slovo", 2, 2);
        editor.toggle_comment();
        assert_eq!(editor.text(), "%% slovo %%");
        assert_eq!(editor.selection().head, 5);
    }

    #[test]
    fn headings_and_lists_are_set_replaced_and_toggled() {
        let mut editor = at("Nadpis", 0, 0);
        editor.set_heading(2);
        assert_eq!(editor.text(), "## Nadpis");
        editor.set_heading(1);
        assert_eq!(editor.text(), "# Nadpis");
        editor.set_heading(1);
        assert_eq!(editor.text(), "Nadpis");

        let mut editor = at("a\n  b\n\nc", 0, 8);
        editor.toggle_list(ListKind::Numbered);
        assert_eq!(editor.text(), "1. a\n  2. b\n\n3. c");
        editor.toggle_list(ListKind::Bullet);
        assert_eq!(editor.text(), "- a\n  - b\n\n- c");
        editor.toggle_list(ListKind::Task);
        assert_eq!(editor.text(), "- [ ] a\n  - [ ] b\n\n- [ ] c");
        let len = editor.text().chars().count();
        editor.set_selection(0, len);
        editor.toggle_list(ListKind::Task);
        assert_eq!(editor.text(), "a\n  b\n\nc");
    }

    #[test]
    fn dragged_selection_moves_or_copies_in_one_undo() {
        let mut editor = at("jedna dva tři", 0, 6);
        editor.move_selection_to(13, false);
        assert_eq!(editor.text(), "dva třijedna ");
        assert_eq!(editor.selection().range(), 7..13);
        assert!(editor.undo());
        assert_eq!(editor.text(), "jedna dva tři");
        let mut editor = at("jedna dva", 6, 9);
        editor.move_selection_to(0, true);
        assert_eq!(editor.text(), "dvajedna dva");
        editor.move_selection_to(1, false);
        assert_eq!(editor.text(), "dvajedna dva");
    }

    #[test]
    fn link_wraps_the_selection_and_takes_the_url() {
        let mut editor = at("viz Samar", 4, 9);
        editor.insert_link(Some("https://example.com"));
        assert_eq!(editor.text(), "viz [Samar](https://example.com)");
        assert_eq!(editor.selection().head, editor.text().chars().count());
        let mut editor = at("viz Samar", 4, 9);
        editor.insert_link(None);
        assert_eq!(editor.text(), "viz [Samar]()");
        assert_eq!(editor.selection().head, 12);
        let mut editor = at("", 0, 0);
        editor.insert_link(None);
        assert_eq!(
            (editor.text().as_str(), editor.selection().head),
            ("[]()", 1)
        );
        assert!(looks_like_url("https://x.cz/a?b=1"));
        assert!(!looks_like_url("ahoj světe"));
    }

    #[test]
    fn enter_in_an_ordered_list_renumbers_the_rest_in_one_undo() {
        let text = "1. a\n2. b\n   - vnořené\n3. c\n\n1. jiný";
        let mut editor = at(text, 4, 4);
        editor.insert_newline();
        assert_eq!(
            editor.text(),
            "1. a\n2. \n3. b\n   - vnořené\n4. c\n\n1. jiný"
        );
        assert!(editor.undo());
        assert_eq!(editor.text(), text);
    }
}
