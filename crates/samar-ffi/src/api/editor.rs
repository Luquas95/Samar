//! Editor: zvýraznění syntaxe na spany, doplňování, vlastnosti frontmatteru.
//!
//! Funkce tady nepotřebují vault (jen text), kromě těch, které to mají v parametrech.

use samar_md::{Class, Highlighter, LineBlock, LineMarks, PropertyKind, PropertyValue, Token};

use crate::dto::{
    ColorSpan, CompletionDto, HighlightResult, LineInfo, MathSpanDto, PropertiesResult,
    PropertyDto, RenderBlock, StyledSpan, TagSpanDto, TaskBoxDto, TextEditDto,
};
use crate::error::{FfiError, FfiResult};
use crate::text::{byte_at, utf16_at};

fn class_name(class: Class) -> Option<&'static str> {
    Some(match class {
        Class::Text => return None,
        Class::Marker => "marker",
        Class::Heading => "heading",
        Class::Quote => "quote",
        Class::Code => "code",
        Class::Link => "link",
        Class::Tag => "tag",
        Class::Highlight => "highlight",
        Class::Comment => "comment",
        Class::Strike => "strike",
        Class::Frontmatter => "frontmatter",
        Class::Footnote => "footnote",
        Class::TaskMeta => "task-meta",
        Class::Token(token) => match token {
            Token::Keyword => "token-keyword",
            Token::Function => "token-function",
            Token::Type => "token-type",
            Token::Constant => "token-constant",
            Token::Number => "token-number",
            Token::String => "token-string",
            Token::Comment => "token-comment",
            Token::Operator => "token-operator",
            Token::Property => "token-property",
            Token::Variable => "token-variable",
        },
    })
}

fn color_hex(color: [u8; 4]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        color[0], color[1], color[2], color[3]
    )
}

fn block_name(block: &LineBlock) -> &'static str {
    match block {
        LineBlock::Rule => "rule",
        LineBlock::FenceOpen => "fence-open",
        LineBlock::Code => "code",
        LineBlock::FenceClose => "fence-close",
        LineBlock::FrontmatterStart => "frontmatter-start",
        LineBlock::Frontmatter => "frontmatter",
        LineBlock::FrontmatterEnd => "frontmatter-end",
        LineBlock::CalloutHeader { .. } => "callout-header",
        LineBlock::CalloutBody => "callout-body",
    }
}

/// Rozpracovaný blok k vykreslení (ohrada ```` ```mermaid ````, ```` ```math ```` nebo `$$`).
struct OpenBlock {
    kind: &'static str,
    start_line: usize,
    source: Vec<String>,
}

/// Rozbor všech řádků dokumentu přes `Highlighter` jako na desktopu: nadpis Setext (`Nadpis`
/// a pod ním `===`) závisí na dalším řádku, což rozbor po jednotlivých řádcích nevidí.
pub(crate) fn document_marks(lines: &[&str]) -> Vec<Option<LineMarks>> {
    let mut analyzed: Vec<Option<LineMarks>> = vec![None; lines.len()];
    let mut highlighter = Highlighter::default();
    highlighter.reset(lines.len());
    highlighter.update(
        0,
        lines.len(),
        |index| {
            lines
                .get(index)
                .map_or_else(String::new, |line| (*line).to_owned())
        },
        |index, marks| {
            if let Some(slot) = analyzed.get_mut(index) {
                *slot = Some(marks);
            }
        },
    );
    analyzed
}

/// `highlight()`: celý text po řádcích ([`document_marks`], stav se přenáší mezi řádky).
/// Pozice jsou v UTF-16 v celém textu.
///
/// Bloky k vykreslení (`blocks`) jsou ohrady ```` ```mermaid ````, ```` ```math ```` a bloky
/// matematiky `$$` na samostatných řádcích: jádro hlásí řádek `$$` jako úvodní ohradu jazyka
/// `math` (`samar_md::MATH_LANGUAGE`, ADR 0033) a druhý `$$` jako závěrečnou, stejně jako na
/// desktopu. Neuzavřený blok na konci textu se nehlásí.
pub fn highlight(text: &str) -> HighlightResult {
    let mut out = HighlightResult::default();
    let raw_lines: Vec<&str> = text.split('\n').collect();
    let lines: Vec<&str> = raw_lines
        .iter()
        .map(|raw| raw.strip_suffix('\r').unwrap_or(raw))
        .collect();
    let mut analyzed = document_marks(&lines);
    let mut line_start_unit = 0;
    let mut open: Option<OpenBlock> = None;
    for (number, raw) in raw_lines.iter().enumerate() {
        let line = lines.get(number).copied().unwrap_or("");
        let at = |byte: usize| line_start_unit + utf16_at(line, byte);
        let Some(marks) = analyzed.get_mut(number).and_then(Option::take) else {
            line_start_unit += raw.encode_utf16().count() + 1;
            continue;
        };

        for segment in &marks.segments {
            if let Some(style) = class_name(segment.style.class) {
                out.spans.push(StyledSpan {
                    start: at(segment.range.start),
                    end: at(segment.range.end),
                    style: style.to_owned(),
                    bold: segment.style.bold,
                    italic: segment.style.italic,
                });
            } else if segment.style.bold || segment.style.italic {
                out.spans.push(StyledSpan {
                    start: at(segment.range.start),
                    end: at(segment.range.end),
                    style: "text".to_owned(),
                    bold: segment.style.bold,
                    italic: segment.style.italic,
                });
            }
        }
        for fill in &marks.fills {
            out.fills.push(ColorSpan {
                start: at(fill.range.start),
                end: at(fill.range.end),
                color: fill.color.map(color_hex),
            });
        }
        for tint in &marks.tints {
            out.tints.push(ColorSpan {
                start: at(tint.range.start),
                end: at(tint.range.end),
                color: Some(color_hex(tint.color)),
            });
        }
        for tag in &marks.tags {
            out.tags.push(TagSpanDto {
                start: at(tag.range.start),
                end: at(tag.range.end),
                name: tag.name.clone(),
            });
        }
        // Řádek vzorců tabulky `<!-- TBLFM: @2$4=$2*$3 -->` je celý komentář; jeho `$…$` nejsou
        // matematika (jádro je ve `math` přesto hlásí).
        let math = if marks.table_formula {
            &[][..]
        } else {
            &marks.math[..]
        };
        for math in math {
            out.math.push(MathSpanDto {
                start: at(math.range.start),
                end: at(math.range.end),
                latex: math.latex.clone(),
            });
        }

        let callout = match &marks.block {
            Some(LineBlock::CalloutHeader { kind, .. }) => Some(kind.clone()),
            _ => None,
        };
        if marks.heading.is_some() || marks.task.is_some() || marks.block.is_some() {
            out.lines.push(LineInfo {
                line: number,
                heading: marks.heading,
                task: marks.task.as_ref().map(|task| TaskBoxDto {
                    start: at(task.range.start),
                    end: at(task.range.end),
                    status: task.status.to_string(),
                    checked: task.checked(),
                }),
                block: marks.block.as_ref().map(|b| block_name(b).to_owned()),
                callout,
                code_language: marks.code_language.clone(),
            });
        }

        match &marks.block {
            Some(LineBlock::FenceOpen) if open.is_none() => {
                let kind = match marks.code_language.as_deref() {
                    Some(samar_md::MERMAID_LANGUAGE) => Some("mermaid"),
                    Some(samar_md::MATH_LANGUAGE) => Some("math"),
                    _ => None,
                };
                open = kind.map(|kind| OpenBlock {
                    kind,
                    start_line: number,
                    source: Vec::new(),
                });
            }
            Some(LineBlock::FenceClose) if open.is_some() => {
                if let Some(block) = open.take() {
                    out.blocks.push(RenderBlock {
                        kind: block.kind.to_owned(),
                        start_line: block.start_line,
                        end_line: number,
                        source: block.source.join("\n"),
                    });
                }
            }
            _ => {
                if let Some(block) = open.as_mut() {
                    block.source.push(line.to_owned());
                }
            }
        }

        line_start_unit += raw.encode_utf16().count() + 1;
    }
    out
}

/// `completionAt()`: co se u kurzoru (`cursor` v UTF-16) doplňuje: `[[…` (poznámka, nadpis,
/// blok) nebo `#tag`. `None` = nic.
pub fn completion_at(text: &str, cursor: usize) -> Option<CompletionDto> {
    let byte = byte_at(text, cursor);
    if let Some(found) = samar_md::completion_at(text, byte) {
        let kind = match found.kind {
            samar_md::CompletionKind::Note => "note",
            samar_md::CompletionKind::Heading => "heading",
            samar_md::CompletionKind::Block => "block",
        };
        return Some(CompletionDto {
            kind: kind.to_owned(),
            note: found.note,
            query: found.query,
            replace_start: utf16_at(text, found.replace.start),
            replace_end: utf16_at(text, found.replace.end),
        });
    }
    tag_completion(text, byte)
}

/// Rozepsaný tag `#abc` končící na `byte`: `#` na začátku řádku nebo za mezerou, za ním znaky tagu.
fn tag_completion(text: &str, byte: usize) -> Option<CompletionDto> {
    let line_start = text[..byte].rfind('\n').map_or(0, |n| n + 1);
    let before = &text[line_start..byte];
    let hash = before.rfind('#')?;
    let query = &before[hash + 1..];
    let tag_char = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '/');
    let boundary = before[..hash]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    let numeric = !query.is_empty() && query.chars().all(|c| c.is_ascii_digit());
    if !boundary || numeric || !query.chars().all(tag_char) {
        return None;
    }
    let start = line_start + hash + 1;
    Some(CompletionDto {
        kind: "tag".to_owned(),
        note: String::new(),
        query: query.to_owned(),
        replace_start: utf16_at(text, start),
        replace_end: utf16_at(text, byte),
    })
}

/// `properties()`: vlastnosti frontmatteru.
pub fn properties(text: &str) -> PropertiesResult {
    match samar_md::property_entries(text) {
        Some(entries) => PropertiesResult {
            valid: true,
            entries: entries
                .into_iter()
                .map(|entry| PropertyDto {
                    key: entry.key,
                    kind: entry.value.kind().as_str().to_owned(),
                    text: entry.value.as_text(),
                    list: match &entry.value {
                        PropertyValue::List(items) => items.clone(),
                        _ => Vec::new(),
                    },
                    checked: match entry.value {
                        PropertyValue::Checkbox(checked) => Some(checked),
                        _ => None,
                    },
                })
                .collect(),
        },
        // Bez frontmatteru je seznam prázdný a platný; s frontmatterem je to chyba YAML.
        None => PropertiesResult {
            valid: !text.starts_with("---"),
            entries: Vec::new(),
        },
    }
}

/// Převede úpravu jádra (bajty) na úpravu pro Kotlin (UTF-16).
pub(crate) fn edit_dto(old: &str, edit: &samar_md::TextEdit) -> TextEditDto {
    let mut new = String::with_capacity(old.len() + edit.text.len());
    new.push_str(&old[..edit.range.start]);
    new.push_str(&edit.text);
    new.push_str(&old[edit.range.end..]);
    TextEditDto {
        start: utf16_at(old, edit.range.start),
        end: utf16_at(old, edit.range.end),
        text: edit.text.clone(),
        selection_start: utf16_at(&new, edit.selection.start),
        selection_end: utf16_at(&new, edit.selection.end),
    }
}

/// `setProperty()`: nastaví vlastnost (`input` = text pole podle typu `kind`; u seznamu položky
/// oddělené čárkou), `input == null` vlastnost odebere. `None` = beze změny.
pub fn set_property(
    text: &str,
    key: &str,
    kind: &str,
    input: Option<&str>,
) -> FfiResult<Option<TextEditDto>> {
    let Some(input) = input else {
        return Ok(samar_md::remove_property(text, key).map(|edit| edit_dto(text, &edit)));
    };
    let kind = PropertyKind::parse(kind)
        .ok_or_else(|| FfiError::invalid(format!("Neznámý typ vlastnosti „{kind}“.")))?;
    let value = PropertyValue::from_input(kind, input).ok_or_else(|| {
        FfiError::invalid(format!(
            "„{input}“ není platná hodnota typu {}.",
            kind.as_str()
        ))
    })?;
    let edit = samar_md::set_property(text, key, &value);
    Ok(Some(edit_dto(text, &edit)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlighting_reports_utf16_positions() {
        let text = "# Nadpis\nčeský **tučný** #tag\n- [x] hotovo";
        let result = highlight(text);
        let heading = result.lines.iter().find(|l| l.line == 0).expect("nadpis");
        assert_eq!(heading.heading, Some(1));
        let tag = result.tags.first().expect("tag");
        assert_eq!(tag.name, "tag");
        // „# Nadpis\n“ = 9 jednotek, „český **tučný** “ = 16.
        assert_eq!((tag.start, tag.end), (25, 29));
        let task = result
            .lines
            .iter()
            .find_map(|l| l.task.clone())
            .expect("úkol");
        assert!(task.checked);
        assert!(result.spans.iter().any(|s| s.bold));
    }

    #[test]
    fn setext_headings_are_highlighted_like_on_the_desktop() {
        let text = "Nadpis\n===\n\nPodnadpis\n---\n\ntext\n";
        let result = highlight(text);
        let level = |line: usize| {
            result
                .lines
                .iter()
                .find(|l| l.line == line)
                .and_then(|l| l.heading)
        };
        assert_eq!(level(0), Some(1));
        assert_eq!(level(3), Some(2));
        assert_eq!(level(6), None);
        assert!(
            result
                .spans
                .iter()
                .any(|s| s.start == 0 && s.style == "heading"),
            "{:?}",
            result.spans
        );
        // Podtržení je značka, ne vodorovná čára.
        assert!(
            !result
                .lines
                .iter()
                .any(|l| l.line == 4 && l.block.as_deref() == Some("rule"))
        );
    }

    #[test]
    fn mermaid_fences_become_render_blocks() {
        let text = "a\n```mermaid\ngraph TD\nA-->B\n```\nb";
        let result = highlight(text);
        assert_eq!(result.blocks.len(), 1);
        let block = &result.blocks[0];
        assert_eq!(block.kind, "mermaid");
        assert_eq!((block.start_line, block.end_line), (1, 4));
        assert_eq!(block.source, "graph TD\nA-->B");
    }

    #[test]
    fn display_math_blocks_become_render_blocks() {
        let text = "úvod\n$$\n\\frac{a}{b}\n+ c\n$$\n```math\nx^2\n```\n$$\nneuzavřený";
        let result = highlight(text);
        let blocks: Vec<(&str, usize, usize, &str)> = result
            .blocks
            .iter()
            .map(|b| (b.kind.as_str(), b.start_line, b.end_line, b.source.as_str()))
            .collect();
        assert_eq!(
            blocks,
            [("math", 1, 4, "\\frac{a}{b}\n+ c"), ("math", 5, 7, "x^2"),]
        );
        let open = result.lines.iter().find(|l| l.line == 1).expect("ohrada");
        assert_eq!(open.block.as_deref(), Some("fence-open"));
        assert_eq!(open.code_language.as_deref(), Some("math"));
    }

    #[test]
    fn table_formula_lines_have_no_inline_math() {
        let text =
            "| a | b |\n|---|---|\n| 1 | 2 |\n<!-- TBLFM: @2$4..@>$4=$2*$3 -->\nvzorec $x^2$";
        let result = highlight(text);
        let latex: Vec<&str> = result.math.iter().map(|m| m.latex.as_str()).collect();
        assert_eq!(latex, ["x^2"]);
    }

    #[test]
    fn completion_covers_links_and_tags() {
        let link = completion_at("viz [[Pozn", 10).expect("odkaz");
        assert_eq!(link.kind, "note");
        assert_eq!(link.query, "Pozn");
        assert_eq!((link.replace_start, link.replace_end), (6, 10));
        let tag = completion_at("úkol #proj", 10).expect("tag");
        assert_eq!(tag.kind, "tag");
        assert_eq!(tag.query, "proj");
        assert_eq!(tag.replace_start, 6);
        assert!(completion_at("a#b", 3).is_none());
    }

    #[test]
    fn properties_are_read_and_written() {
        let text = "---\ntags: [a, b]\nhotovo: true\n---\nText";
        let props = properties(text);
        assert!(props.valid);
        assert_eq!(props.entries.len(), 2);
        assert_eq!(props.entries[0].list, ["a", "b"]);
        assert_eq!(props.entries[1].checked, Some(true));
        let edit = set_property("Text", "stav", "text", Some("nový"))
            .expect("úprava")
            .expect("změna");
        assert_eq!((edit.start, edit.end), (0, 0));
        assert!(edit.text.contains("stav: nový"));
        assert!(set_property("Text", "x", "neznamy", Some("1")).is_err());
    }
}
