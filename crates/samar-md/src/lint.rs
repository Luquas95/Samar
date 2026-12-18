//! Linter poznámek (jako plugin Linter): pravidla formátování z `[linter]` v `config.toml`.
//! Pracuje po řádcích, frontmatter, obsah bloků kódu (i odsazeného) a matematiky nechává beze změny
//! a pamatuje si, odkud který řádek výsledku pochází (aby kurzor zůstal na svém řádku).

use crate::properties::{PropertyValue, set_property};

/// Pravidla linteru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintRules {
    /// Odstranit mezery na konci řádků. Dvě a víc mezer za textem, po kterém na dalším řádku
    /// pokračuje text, jsou zalomení řádku: zůstanou právě dvě.
    pub trailing_spaces: bool,
    /// Nejvíc tolik prázdných řádků za sebou (`0` = pravidlo vypnuté).
    pub max_blank_lines: usize,
    /// Prázdný řádek před nadpisem a za ním.
    pub heading_blank_lines: bool,
    /// Značka odrážek (`-`, `*`, `+`); `None` = neměnit.
    pub list_marker: Option<char>,
    /// Soubor končí právě jedním koncem řádku.
    pub final_newline: bool,
}

impl Default for LintRules {
    fn default() -> Self {
        Self {
            trailing_spaces: true,
            max_blank_lines: 1,
            heading_blank_lines: true,
            list_marker: None,
            final_newline: true,
        }
    }
}

/// Výsledek linteru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linted {
    pub text: String,
    /// Pro každý řádek vstupu řádek výsledku, na který připadl (smazaný řádek = následující).
    pub line_map: Vec<usize>,
}

impl Linted {
    /// Kam se posune kurzor z řádku `line` vstupu.
    pub fn map_line(&self, line: usize) -> usize {
        self.line_map
            .get(line)
            .copied()
            .unwrap_or_else(|| self.text.lines().count().saturating_sub(1))
    }
}

/// Druh řádku pro pravidla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Frontmatter, obsah bloku kódu nebo matematiky: beze změny.
    Verbatim,
    Blank,
    Heading,
    Other,
}

/// Upraví text podle pravidel. `modified` = (klíč, hodnota) vlastnosti s časem úpravy, kterou
/// linter nastaví ve frontmatteru (`[linter] modified-property`).
pub fn lint(text: &str, rules: &LintRules, modified: Option<(&str, &str)>) -> Linted {
    let mut source = text.to_owned();
    let mut shift = 0isize;
    if let Some((key, value)) = modified {
        let had_frontmatter = source.lines().next().is_some_and(|l| l.trim_end() == "---");
        let edit = set_property(&source, key, &PropertyValue::Text(value.to_owned()));
        if !had_frontmatter {
            shift = edit.text.lines().count() as isize;
        }
        source.replace_range(edit.range, &edit.text);
    }

    let lines: Vec<&str> = source.lines().collect();
    let kinds = classify(&lines);
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut blank_run = 0;
    // Pozice prázdných řádků, které linter vložil (kurzor na ně nepřechází).
    let mut inserted = std::collections::HashSet::new();
    for (index, (line, kind)) in lines.iter().zip(&kinds).enumerate() {
        let kind = *kind;
        if kind == Kind::Blank {
            blank_run += 1;
            if rules.max_blank_lines > 0 && blank_run > rules.max_blank_lines {
                continue;
            }
            out.push((index, String::new()));
            continue;
        }
        blank_run = 0;
        let last_filled = out.last().is_some_and(|(_, l)| !l.is_empty());
        let after_heading = out
            .last()
            .is_some_and(|(i, l)| !l.is_empty() && kinds.get(*i) == Some(&Kind::Heading));
        // Prázdný řádek před nadpisem (ne na začátku souboru) a za ním.
        if rules.heading_blank_lines && (kind == Kind::Heading && last_filled || after_heading) {
            inserted.insert(out.len());
            out.push((index, String::new()));
        }
        if kind == Kind::Verbatim {
            out.push((index, (*line).to_owned()));
            continue;
        }
        let mut fixed = (*line).to_owned();
        if rules.trailing_spaces {
            // Zalomení má smysl, jen když na dalším řádku pokračuje text.
            let continues = kinds
                .get(index + 1)
                .is_some_and(|next| matches!(next, Kind::Other | Kind::Heading));
            fixed = trim_trailing(&fixed, continues);
        }
        if let Some(marker) = rules.list_marker {
            fixed = unify_marker(&fixed, marker);
        }
        out.push((index, fixed));
    }
    // Prázdné řádky na konci souboru nemají smysl, když se hlídá konec souboru.
    if rules.final_newline {
        while out
            .last()
            .is_some_and(|(i, l)| l.is_empty() && kinds.get(*i) != Some(&Kind::Verbatim))
        {
            out.pop();
        }
    }

    let mut result = out
        .iter()
        .map(|(_, l)| l.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let ends_with_newline = source.ends_with('\n');
    if rules.final_newline {
        if !result.is_empty() {
            result.push('\n');
        }
    } else if ends_with_newline {
        result.push('\n');
    }

    // Mapa řádků vstupu (původního textu, ne s doplněným frontmatterem) na řádky výsledku.
    let input_lines = text.lines().count().max(1);
    let line_map = (0..input_lines)
        .map(|old| {
            let shifted = (old as isize + shift).max(0) as usize;
            out.iter()
                .enumerate()
                .position(|(at, (i, _))| *i >= shifted && !inserted.contains(&at))
                .unwrap_or_else(|| out.len().saturating_sub(1))
        })
        .collect();
    Linted {
        text: result,
        line_map,
    }
}

/// Rozdělí řádky na frontmatter, bloky (beze změny), prázdné, nadpisy a ostatní.
fn classify(lines: &[&str]) -> Vec<Kind> {
    let mut kinds = Vec::with_capacity(lines.len());
    let mut index = 0;
    if lines.first().is_some_and(|l| l.trim_end() == "---")
        && let Some(end) = lines
            .iter()
            .skip(1)
            .position(|l| matches!(l.trim_end(), "---" | "..."))
    {
        for _ in 0..end + 2 {
            kinds.push(Kind::Verbatim);
        }
        index = end + 2;
    }
    let mut fence: Option<String> = None;
    // Odsazený blok kódu (4 mezery nebo tabulátor) začíná po prázdném řádku a nesmí být
    // pokračováním seznamu; běží, dokud jsou řádky odsazené nebo prázdné.
    let mut indented_code = false;
    let mut after_blank = true;
    let mut in_list = false;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start();
        let code_indent = line.starts_with('\t') || line.starts_with("    ");
        if indented_code {
            if code_indent {
                kinds.push(Kind::Verbatim);
                index += 1;
                continue;
            }
            if line.trim().is_empty() {
                // Prázdný řádek uvnitř bloku: kód pokračuje, je-li další řádek zase odsazený.
                let next = lines[index + 1..].iter().find(|l| !l.trim().is_empty());
                if next.is_some_and(|l| l.starts_with('\t') || l.starts_with("    ")) {
                    kinds.push(Kind::Verbatim);
                    index += 1;
                    continue;
                }
            }
            indented_code = false;
        }
        if fence.is_none() && code_indent && after_blank && !in_list && !line.trim().is_empty() {
            indented_code = true;
            kinds.push(Kind::Verbatim);
            index += 1;
            continue;
        }
        if fence.is_none() && !line.trim().is_empty() {
            let indent = line.len() - trimmed.len();
            in_list = is_list_item(trimmed) || (in_list && indent >= 2);
        }
        after_blank = line.trim().is_empty();
        if let Some(open) = &fence {
            kinds.push(Kind::Verbatim);
            if trimmed.starts_with(open.as_str())
                && trimmed.trim_end().chars().all(|c| open.starts_with(c))
            {
                fence = None;
            }
            index += 1;
            continue;
        }
        let opener: String = trimmed
            .chars()
            .take_while(|c| *c == '`' || *c == '~')
            .collect();
        if opener.len() >= 3
            && opener
                .chars()
                .all(|c| c == opener.chars().next().unwrap_or('`'))
        {
            fence = Some(opener);
            kinds.push(Kind::Verbatim);
        } else if trimmed.trim_end() == "$$" {
            fence = Some("$$".to_owned());
            kinds.push(Kind::Verbatim);
        } else if line.trim().is_empty() {
            kinds.push(Kind::Blank);
        } else if is_heading(line) {
            kinds.push(Kind::Heading);
        } else {
            kinds.push(Kind::Other);
        }
        index += 1;
    }
    kinds
}

/// Začíná řádek (bez odsazení) položkou seznamu: `- `, `* `, `+ `, `1. `, `1) `?
fn is_list_item(trimmed: &str) -> bool {
    let mut chars = trimmed.chars();
    match chars.next() {
        Some('-' | '*' | '+') => matches!(chars.next(), Some(' ' | '\t') | None),
        Some(c) if c.is_ascii_digit() => {
            let rest = trimmed.trim_start_matches(|c: char| c.is_ascii_digit());
            rest.starts_with(". ") || rest.starts_with(") ")
        }
        _ => false,
    }
}

/// ATX nadpis: 1–6 `#` a mezera (`#tag` je tag, ne nadpis).
fn is_heading(line: &str) -> bool {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    (1..=6).contains(&hashes) && line[hashes..].starts_with([' ', '\t'])
}

fn trim_trailing(line: &str, continues: bool) -> String {
    let trimmed = line.trim_end();
    let tail = &line[trimmed.len()..];
    // Dvě a víc mezer za textem jsou v Markdownu zalomení řádku; zůstanou právě dvě.
    if continues && tail.len() >= 2 && tail.bytes().all(|b| b == b' ') && !trimmed.is_empty() {
        format!("{trimmed}  ")
    } else {
        trimmed.to_owned()
    }
}

fn unify_marker(line: &str, marker: char) -> String {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    let mut chars = rest.chars();
    match (chars.next(), chars.next()) {
        (Some(c @ ('-' | '*' | '+')), Some(' ')) if c != marker => {
            // `* * *` a `- - -` jsou vodorovné čáry, ne seznam.
            if rest
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .all(|ch| ch == c)
            {
                return line.to_owned();
            }
            format!("{}{marker}{}", &line[..indent], &rest[1..])
        }
        _ => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> String {
        lint(text, &LintRules::default(), None).text
    }

    #[test]
    fn indented_code_is_left_alone() {
        let rules = LintRules {
            list_marker: Some('-'),
            ..LintRules::default()
        };
        let text =
            "Text\n\n    * kód   \n\n    další kód\t\n\nPo kódu  \n* položka\n    pokračování\n";
        let out = lint(text, &rules, None).text;
        assert_eq!(
            out,
            "Text\n\n    * kód   \n\n    další kód\t\n\nPo kódu  \n- položka\n    pokračování\n"
        );
    }

    #[test]
    fn three_or_more_trailing_spaces_stay_a_line_break() {
        assert_eq!(run("a   \nb\n"), "a  \nb\n");
        assert_eq!(run("a  \nb\n"), "a  \nb\n");
        assert_eq!(run("a \nb\n"), "a\nb\n");
        // Na konci odstavce a souboru zalomení nic neznamená.
        assert_eq!(run("a   \n\nb   \n"), "a\n\nb\n");
        assert_eq!(run("a\t\t\nb\n"), "a\nb\n");
    }

    /// Ukázka ve fixtuře `Údržba.md`: tři mezery před dalším řádkem textu zůstanou zalomením
    /// (dvě mezery), na konci odstavce zmizí a odsazený kód zůstane beze změny.
    #[test]
    fn maintenance_fixture_keeps_line_breaks_and_indented_code() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/vault/Údržba.md"
        );
        let text = std::fs::read_to_string(path).expect("fixtura");
        let rules = LintRules {
            list_marker: Some('-'),
            ..LintRules::default()
        };
        let out = lint(&text, &rules, None).text;
        assert!(text.contains("zalomení,   \nlinter"), "{text}");
        assert!(out.contains("zalomení,  \nlinter"), "{out}");
        assert!(text.contains("ořízne.   \n"), "{text}");
        assert!(out.contains("ořízne.\n\n"), "{out}");
        let code = "\n    * položka v kódu   \n    další řádek kódu   \n";
        assert!(text.contains(code), "{text}");
        assert!(out.contains(code), "{out}");
        // Odrážky mimo kód se sjednotí.
        assert!(
            out.contains("-   Linter:") && !out.contains("*   Linter:"),
            "{out}"
        );
    }

    #[test]
    fn trailing_spaces_blank_lines_and_final_newline() {
        assert_eq!(run("a  \nb   \nc\t\n\n\n\nd\n\n\n"), "a  \nb  \nc\n\nd\n");
        assert_eq!(run("a"), "a\n");
        assert_eq!(run(""), "");
        let rules = LintRules {
            final_newline: false,
            max_blank_lines: 0,
            ..LintRules::default()
        };
        assert_eq!(lint("a\n\n\n\nb", &rules, None).text, "a\n\n\n\nb");
    }

    #[test]
    fn headings_get_blank_lines_but_tags_do_not() {
        assert_eq!(
            run("úvod\n# Nadpis\ntext\n#tag\n## Další\n"),
            "úvod\n\n# Nadpis\n\ntext\n#tag\n\n## Další\n"
        );
        assert_eq!(run("# První\n\ntext\n"), "# První\n\ntext\n");
        assert_eq!(
            run("---\na: 1\n---\n# Nadpis\n"),
            "---\na: 1\n---\n\n# Nadpis\n"
        );
    }

    #[test]
    fn code_blocks_and_frontmatter_stay_as_they_are() {
        let text =
            "---\nklíč: x   \n---\n\n```py\nx = 1   \n\n\n\n# komentář\n```\n\n$$\na  \n$$\n";
        assert_eq!(run(text), text);
    }

    #[test]
    fn list_markers_are_unified_except_rules() {
        let rules = LintRules {
            list_marker: Some('-'),
            ..LintRules::default()
        };
        assert_eq!(
            lint("* a\n  + b\n- c\n* * *\n*kurzíva*\n", &rules, None).text,
            "- a\n  - b\n- c\n* * *\n*kurzíva*\n"
        );
    }

    #[test]
    fn modified_property_is_set_and_lines_are_mapped() {
        let out = lint(
            "a\n\n\n\nb\n",
            &LintRules::default(),
            Some(("upraveno", "2026-11-12 10:00")),
        );
        assert_eq!(out.text, "---\nupraveno: 2026-11-12 10:00\n---\na\n\nb\n");
        // Řádek „b“ (4) je teď 5., smazané prázdné řádky připadnou na „b“.
        assert_eq!(out.map_line(0), 3);
        assert_eq!(out.map_line(2), 5);
        assert_eq!(out.map_line(4), 5);
        let out = lint(
            "---\nupraveno: x\n---\ntext\n",
            &LintRules::default(),
            Some(("upraveno", "y")),
        );
        assert_eq!(out.text, "---\nupraveno: y\n---\ntext\n");
        assert_eq!(out.map_line(3), 3);
        // Kurzor pod nadpisem zůstane na svém řádku, ne na vloženém prázdném.
        let out = lint("# A\ntext\n", &LintRules::default(), None);
        assert_eq!(out.text, "# A\n\ntext\n");
        assert_eq!(out.map_line(1), 2);
    }
}
