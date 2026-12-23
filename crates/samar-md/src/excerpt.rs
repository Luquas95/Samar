//! Řádky náhledu úryvku poznámky (embed, náhled odkazu, widgety plochy Domů): zdrojový
//! Markdown rozebraný stejně jako v editoru, bez značek, které Live Preview skrývá. Sdílí ho
//! počítač i Android (přes `samar-ffi`), proto je tady a ne v aplikaci.

use std::ops::Range;

use crate::{Class, Highlighter, LineBlock, LineMarks};

/// Nejvíc řádků obsahu v jednom panelu; zbytek zkrátí „…“.
pub const MAX_LINES: usize = 14;

/// Odstraní z řádků úvodní nadpis, který panel už ukazuje v titulku (shoduje se s `title`
/// bez ohledu na velikost písmen), a prázdný řádek za ním.
pub fn drop_leading_title(lines: &mut Vec<EmbedLine>, title: &str) {
    let is_title = lines
        .first()
        .is_some_and(|(text, bold)| *bold && text.to_lowercase() == title.trim().to_lowercase());
    if is_title {
        lines.remove(0);
        if lines.first().is_some_and(|(text, _)| text.is_empty()) {
            lines.remove(0);
        }
    }
}

/// Řádek panelu: text a zda je tučný (nadpis).
pub type EmbedLine = (String, bool);

/// Řádky panelu pro zdrojový Markdown úryvku: rozebrané stejně jako v editoru (bez značek,
/// které Live Preview skrývá), zalomené na `columns` znaků, nejvýš [`MAX_LINES`]. Nadpisy
/// (i Setext) a záhlaví tabulek jsou tučně, odrážky a úkoly mají symboly, buňky tabulky
/// oddělují svislé čáry a obrázek se ukáže jako jeho název.
pub fn display_lines(text: &str, columns: usize) -> Vec<EmbedLine> {
    let columns = columns.max(12);
    let source: Vec<&str> = text.lines().collect();
    let mut marks: Vec<Option<LineMarks>> = vec![None; source.len()];
    let mut highlighter = Highlighter::default();
    highlighter.reset(source.len());
    highlighter.update(
        0,
        usize::MAX,
        |index| source[index].to_owned(),
        |index, line_marks| marks[index] = Some(line_marks),
    );
    let mut out: Vec<EmbedLine> = Vec::new();
    let mut previous_blank = true;
    for (index, raw) in source.iter().enumerate() {
        let Some(line_marks) = &marks[index] else {
            continue;
        };
        let line = raw.trim_end();
        let code = matches!(line_marks.block, Some(LineBlock::Code)) || line_marks.indented_code;
        if matches!(
            line_marks.block,
            Some(
                LineBlock::FenceOpen
                    | LineBlock::FenceClose
                    | LineBlock::FrontmatterStart
                    | LineBlock::Frontmatter
                    | LineBlock::FrontmatterEnd
            )
        ) {
            continue;
        }
        if line.trim().is_empty() {
            if !previous_blank {
                out.push((String::new(), false));
            }
            previous_blank = true;
            continue;
        }
        previous_blank = false;
        let header = line_marks
            .table
            .as_ref()
            .is_some_and(|row| !row.is_delimiter())
            && marks
                .get(index + 1)
                .and_then(Option::as_ref)
                .and_then(|next| next.table.as_ref())
                .is_some_and(|row| row.is_delimiter());
        let (content, bold) = if code {
            (line.trim_start().to_owned(), false)
        } else if let Some(image) = &line_marks.image {
            let name = image.target.rsplit('/').next().unwrap_or(&image.target);
            (format!("▣ {name}"), false)
        } else if line_marks.table_formula
            || line_marks.comment_line
            || line_marks
                .table
                .as_ref()
                .is_some_and(|row| row.is_delimiter())
        {
            continue;
        } else if let Some(row) = &line_marks.table {
            let cells: Vec<String> = row
                .cells
                .iter()
                .map(|cell| rendered(line, line_marks, cell.content.clone()))
                .collect();
            (cells.join(" │ "), header)
        } else {
            let shown = rendered(line, line_marks, 0..line.len());
            if shown.trim().is_empty() {
                // Podtržení nadpisu Setext, řádek jen se značkami.
                continue;
            }
            (shown, line_marks.heading.is_some())
        };
        let content = strip_block_id(content.trim_end()).to_owned();
        for wrapped in wrap(&content, columns) {
            out.push((wrapped, bold));
        }
        if out.len() > MAX_LINES {
            break;
        }
    }
    while out.last().is_some_and(|(line, _)| line.is_empty()) {
        out.pop();
    }
    if out.len() > MAX_LINES {
        out.truncate(MAX_LINES);
        out.push(("…".to_owned(), false));
    }
    out
}

/// Text části řádku `range` tak, jak ho ukazuje Live Preview: bez skrytých značek a
/// komentářů, s tečkou místo odrážky, symbolem místo `[ ]` a pruhem místo `>`.
fn rendered(line: &str, marks: &LineMarks, range: Range<usize>) -> String {
    let hidden = |at: usize| {
        marks.hidden.iter().any(|hidden| hidden.contains(&at))
            || marks
                .segments
                .iter()
                .any(|segment| segment.style.class == Class::Comment && segment.range.contains(&at))
    };
    let mut out = String::new();
    for (at, c) in line[range.clone()].char_indices() {
        let at = range.start + at;
        if marks
            .bullet
            .as_ref()
            .is_some_and(|bullet| bullet.start == at)
        {
            out.push('•');
        } else if let Some(task) = marks.task.as_ref().filter(|task| task.range.contains(&at)) {
            if at == task.range.start {
                out.push(if task.status == ' ' { '□' } else { '■' });
            }
        } else if !hidden(at) {
            out.push(c);
        }
    }
    let indent = out.len() - out.trim_start().len();
    let body = out.trim_start();
    let indent = if marks.quote > 0 || marks.block.is_some() {
        0
    } else {
        indent.min(8)
    };
    let bars = if marks.quote > 0 || matches!(marks.block, Some(LineBlock::CalloutBody)) {
        "│ ".repeat(usize::from(marks.quote.max(1)))
    } else {
        String::new()
    };
    format!("{}{bars}{body}", " ".repeat(indent))
}

/// Text bez koncového ID bloku (` ^abc`), jak ho ukazují náhledy a nadpisy odkazů.
pub fn strip_block_id(text: &str) -> &str {
    match text.rsplit_once(" ^") {
        Some((head, id)) if id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => head,
        _ => text,
    }
}

/// Zalomí text po slovech na nejvýš `columns` znaků; delší slovo se nechá celé.
fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let indent: String = text.chars().take_while(|c| *c == ' ').collect();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            format!("{indent}{word}")
        } else {
            format!("{current} {word}")
        };
        if candidate.chars().count() > columns && !current.is_empty() {
            lines.push(std::mem::replace(&mut current, format!("{indent}{word}")));
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Blok kódu z poznámky (widget Blok plochy Domů): jazyk (první slovo za plotem) a zdroj bez
/// řádků s plotem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeBlockSource {
    pub language: String,
    pub source: String,
}

/// `number`. blok kódu (od 1) v textu poznámky; `None`, když tam tolik bloků není.
pub fn nth_code_block(text: &str, number: usize) -> Option<CodeBlockSource> {
    let doc = crate::parse(text);
    let (language, range) = doc
        .blocks
        .iter()
        .filter_map(|block| match &block.kind {
            crate::BlockKind::CodeBlock { language } => {
                Some((language.clone().unwrap_or_default(), block.range.clone()))
            }
            _ => None,
        })
        .nth(number.checked_sub(1)?)?;
    let raw = text.get(range)?;
    // Bez řádků s plotem (```jazyk a ```); odsazený kód zůstane celý.
    let mut lines: Vec<&str> = raw.lines().collect();
    let fence = |line: &&str| {
        let line = line.trim_start();
        line.starts_with("```") || line.starts_with("~~~")
    };
    if lines.first().is_some_and(fence) {
        lines.remove(0);
        if lines.last().is_some_and(fence) {
            lines.pop();
        }
    }
    Some(CodeBlockSource {
        language: language
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned(),
        source: lines.join("\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_become_bold_lines_and_markup_is_dropped() {
        let lines = display_lines(
            "## Cíl ^h1\nPoznámkový **nástroj** s [[Samar|odkazem]] a ==zvýrazněním==.\n\n- položka\n\n![[obr.png]]\n",
            80,
        );
        assert_eq!(
            lines,
            [
                ("Cíl".to_owned(), true),
                (
                    "Poznámkový nástroj s odkazem a zvýrazněním.".to_owned(),
                    false
                ),
                (String::new(), false),
                ("• položka".to_owned(), false),
                (String::new(), false),
                ("▣ obr.png".to_owned(), false),
            ]
        );
    }

    #[test]
    fn tables_tasks_quotes_and_setext_headings_are_formatted() {
        let lines = display_lines(
            "Nadpis\n===\n\n| A | B |\n|---|---|\n| 1 | **2** |\n\n- [ ] úkol\n- [x] hotovo\n\n> citace \\*hvězda\\*\n",
            80,
        );
        assert_eq!(
            lines,
            [
                ("Nadpis".to_owned(), true),
                (String::new(), false),
                ("A │ B".to_owned(), true),
                ("1 │ 2".to_owned(), false),
                (String::new(), false),
                ("□ úkol".to_owned(), false),
                ("■ hotovo".to_owned(), false),
                (String::new(), false),
                ("│ citace *hvězda*".to_owned(), false),
            ]
        );
    }

    #[test]
    fn long_lines_wrap_and_long_texts_are_cut() {
        let lines = display_lines("slovo ".repeat(30).trim(), 24);
        assert!(lines.len() > 5);
        assert!(lines.iter().all(|(l, _)| l.chars().count() <= 24));

        let many = (0..40)
            .map(|i| format!("řádek {i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let cut = display_lines(&many, 80);
        assert_eq!(cut.len(), MAX_LINES + 1);
        assert_eq!(cut.last().unwrap().0, "…");
    }

    #[test]
    fn a_leading_heading_that_repeats_the_title_is_dropped() {
        let mut lines = display_lines("# Samar\n\nPopis.", 80);
        drop_leading_title(&mut lines, "samar");
        assert_eq!(lines, [("Popis.".to_owned(), false)]);

        let mut other = display_lines("## Cíl\nPopis.", 80);
        drop_leading_title(&mut other, "Samar");
        assert_eq!(other.len(), 2);
    }

    #[test]
    fn code_blocks_are_found_by_their_order() {
        let text = "# A\n\n```mermaid\ngraph TD\nA-->B\n```\n\ntext\n\n```tasks\nnot done\n```\n";
        assert_eq!(
            nth_code_block(text, 1),
            Some(CodeBlockSource {
                language: "mermaid".into(),
                source: "graph TD\nA-->B".into()
            })
        );
        assert_eq!(
            nth_code_block(text, 2).map(|b| b.language),
            Some("tasks".into())
        );
        assert_eq!(nth_code_block(text, 3), None);
        assert_eq!(nth_code_block(text, 0), None);
        assert_eq!(nth_code_block(text, usize::MAX), None);
    }
}
