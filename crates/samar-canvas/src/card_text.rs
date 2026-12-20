//! Text karty plátna jako čitelné řádky (UX-36): Markdown bez značek, jak ho ukazuje Live
//! Preview. Značky, které Live Preview skryje (`#`, `**`, hranaté závorky odkazů…), zmizí,
//! odrážka je tečka, úkol zaškrtávátko, řádek tabulky buňky oddělené tečkou. Nadpis si nese
//! úroveň, aby ho plátno vysázelo větším a tučným písmem.

use samar_md::{LineBlock, State, analyze_line};

/// Jeden řádek textu karty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLine {
    pub text: String,
    /// Úroveň nadpisu (1–6), u běžného textu `None`.
    pub heading: Option<u8>,
}

/// Rozloží Markdown karty na řádky bez značek. Prázdné řádky zůstanou (oddělují odstavce),
/// několik za sebou se sloučí do jednoho a na začátku ani na konci nejsou.
pub fn card_lines(markdown: &str) -> Vec<CardLine> {
    let mut state = State::Normal;
    let mut out: Vec<CardLine> = Vec::new();
    // Předchozí řádek byl obyčejný odstavec: další řádek odstavce na něj navazuje (měkké
    // zalomení v Markdownu není nový řádek).
    let mut in_paragraph = false;
    for (index, line) in markdown.lines().enumerate() {
        let (marks, next) = analyze_line(line, state, index == 0);
        state = next;
        let text = match &marks.block {
            // Ohrady a frontmatter nic neukazují, kód zůstane, jak je.
            Some(
                LineBlock::FenceOpen
                | LineBlock::FenceClose
                | LineBlock::FrontmatterStart
                | LineBlock::Frontmatter
                | LineBlock::FrontmatterEnd,
            ) => continue,
            Some(LineBlock::Code) => line.to_owned(),
            Some(LineBlock::Rule) => "───".to_owned(),
            Some(LineBlock::CalloutHeader { kind, title, .. }) => {
                if title.is_empty() {
                    capitalized(kind)
                } else {
                    title.clone()
                }
            }
            Some(LineBlock::CalloutBody) | None => {
                if marks.setext_underline || marks.comment_line {
                    continue;
                }
                match &marks.table {
                    Some(row) if row.is_delimiter() => continue,
                    Some(row) if !row.cells.is_empty() => row
                        .cells
                        .iter()
                        .map(|cell| visible(line, &marks, cell.content.clone()))
                        .collect::<Vec<_>>()
                        .join(" · "),
                    _ => visible(line, &marks, 0..line.len()),
                }
            }
        };
        let text = text.trim_end().to_owned();
        let paragraph = marks.paragraph && marks.heading.is_none();
        if paragraph
            && std::mem::replace(&mut in_paragraph, true)
            && let Some(last) = out.last_mut()
        {
            last.text.push(' ');
            last.text.push_str(text.trim_start());
            continue;
        }
        in_paragraph = paragraph;
        if text.trim().is_empty() {
            if out.last().is_some_and(|last| !last.text.is_empty()) {
                out.push(CardLine {
                    text: String::new(),
                    heading: None,
                });
            }
            continue;
        }
        // Nadpis Setext (`Titulek` a pod ním `===`) má úroveň už na prvním řádku.
        out.push(CardLine {
            text,
            heading: marks.heading,
        });
    }
    while out.last().is_some_and(|last| last.text.is_empty()) {
        out.pop();
    }
    out
}

/// Text úseku `range` řádku bez skrytých značek; odrážka je `•`, zaškrtávátko `☐`/`☑`, citace `│`.
fn visible(line: &str, marks: &samar_md::LineMarks, range: std::ops::Range<usize>) -> String {
    let mut out = String::new();
    let mut at = range.start;
    let quote_end = quote_prefix(line, marks.quote);
    if marks.quote > 0 && at < quote_end {
        out.push_str(&"│ ".repeat(usize::from(marks.quote)));
        at = quote_end;
    }
    while at < range.end {
        if let Some(bullet) = marks.bullet.as_ref().filter(|b| b.start == at) {
            out.push('•');
            at = bullet.end;
            continue;
        }
        if let Some(task) = marks.task.as_ref().filter(|t| t.range.start == at) {
            out.push(if task.status == ' ' { '☐' } else { '☑' });
            at = task.range.end;
            continue;
        }
        if let Some(hidden) = marks
            .hidden
            .iter()
            .find(|hidden| hidden.start <= at && at < hidden.end)
        {
            at = hidden.end;
            continue;
        }
        let Some(c) = line[at..].chars().next() else {
            break;
        };
        out.push(c);
        at += c.len_utf8();
    }
    out
}

/// Konec značek citace (`> > `) na začátku řádku s hloubkou `depth`.
fn quote_prefix(line: &str, depth: u8) -> usize {
    if depth == 0 {
        return 0;
    }
    let mut seen = 0;
    for (index, c) in line.char_indices() {
        match c {
            '>' => seen += 1,
            ' ' | '\t' => {}
            _ => return index,
        }
        if seen > depth {
            return index;
        }
    }
    line.len()
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(markdown: &str) -> Vec<(String, Option<u8>)> {
        card_lines(markdown)
            .into_iter()
            .map(|line| (line.text, line.heading))
            .collect()
    }

    #[test]
    fn markdown_marks_disappear_and_headings_keep_their_level() {
        let lines = texts(
            "# Nápad\nPlátno je kopie **JSON Canvas** a [[Základy|základů]],\ndál\n\n\n- jedna\n- [ ] úkol\n- [x] hotovo\n> citace",
        );
        assert_eq!(
            lines,
            vec![
                ("Nápad".to_owned(), Some(1)),
                (
                    "Plátno je kopie JSON Canvas a základů, dál".to_owned(),
                    None
                ),
                (String::new(), None),
                ("• jedna".to_owned(), None),
                ("☐ úkol".to_owned(), None),
                ("☑ hotovo".to_owned(), None),
                ("│ citace".to_owned(), None),
            ]
        );
    }

    #[test]
    fn tables_code_and_frontmatter_read_as_text() {
        let lines = texts(
            "---\ntags: a\n---\n| Soubor | Obsah |\n| --- | --- |\n| a.md | text |\n\n```rust\nlet a = 1;\n```",
        );
        assert_eq!(
            lines,
            vec![
                ("Soubor · Obsah".to_owned(), None),
                ("a.md · text".to_owned(), None),
                (String::new(), None),
                ("let a = 1;".to_owned(), None),
            ]
        );
    }
}
