//! Markdown parser: CommonMark + GFM + rozšíření Samaru, vždy s pozicemi v původním textu.
//!
//! [`parse`] vrátí [`Document`]: bloky dokumentu (pro editor) a z nich vytěžená metadata
//! (nadpisy, odkazy, tagy, úkoly, frontmatter), která plní index. Všechny pozice jsou bajtové
//! rozsahy v původním textu včetně frontmatteru, takže je editor i index mohou používat přímo.
//!
//! CommonMark a GFM (tabulky, přeškrtnutí, poznámky pod čarou) zajišťuje `pulldown-cmark`;
//! wikilinky, embedy, tagy, ID bloků a úkoly s metadaty (syntaxe pluginu Tasks) se hledají
//! nad zdrojovým textem mimo kód, aby fungovaly i tam, kde je CommonMark nezná.

mod code;
mod excerpt;
mod format;
mod frontmatter;
mod highlight;
mod inline;
mod kanban;
mod links;
mod lint;
mod properties;
mod retag;
mod rewrite;
mod split;
mod stats;
mod table;
mod task;
mod toc;
mod wrap;

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag as MdTag, TagEnd};

pub use code::{Code, Token};
pub use excerpt::{
    CodeBlockSource, EmbedLine, MAX_LINES, display_lines, drop_leading_title, nth_code_block,
    strip_block_id,
};
pub use format::{Decoration, TextEdit, decorate};
pub use frontmatter::{Frontmatter, Property};
pub use highlight::{
    Class, Fill, Fold, FootnoteKind, FootnoteSpan, Highlighter, ImageEmbed, ImageSpan, LineBlock,
    LineMarks, MATH_LANGUAGE, MERMAID_LANGUAGE, MathSpan, NoteEmbed, Segment, State, Style,
    TagSpan, TaskBox, Tint, analyze_line, foreign_block_note, highlight_line, parse_color,
};
pub use inline::is_external;
pub use kanban::{
    Board, Card, KANBAN_PROPERTY, Lane, add_card, add_lane, is_kanban, move_card, toggle_card,
};
pub use links::{Completion, CompletionKind, block_range, completion_at, link_at, section_range};
pub use lint::{
    LintRule, LintRules, Linted, ListStyle, MarkStyle, OrderedStyle, PLUGIN_PROPERTIES, RULES,
    RuleKind, RuleValue, is_plugin_data, lint,
};
pub use properties::{
    PropertyEntry, PropertyKind, PropertyValue, is_date, property_entries, remove_property,
    rename_property, set_property,
};
pub use retag::{rename_tag, renamed_tag};
pub use rewrite::{note_link, note_link_to, rewrite_links};
pub use split::{SplitAt, SplitPart, replace_parts, split_parts};
pub use stats::{TextStats, selection_stats, text_stats};
pub use table::{
    Align, Cell, FormulaError, Table, TableEdit, TableLine, TableOp, edit_table, evaluate_formulas,
    formula_line, new_table, table_from_clipboard, table_line,
};
pub use task::{
    MonthDay, NewInstance, Priority, Recurrence, StatusKind, Task, TaskFields, TaskStatus,
    TaskStatuses, ToggleOptions, Unit, dependencies, edit_task_line, move_task_to_heading,
    plain_task_text, priority_emoji, retag_task_line, set_task_status, task_status_at, toggle_task,
};
pub use toc::{TocItem, TocOptions, toc_items};
pub use wrap::{Wrap, toggle_wrap};

/// Rozparsovaná poznámka.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Document {
    pub frontmatter: Option<Frontmatter>,
    /// Bloky CommonMarku a GFM v pořadí, v jakém začínají (vnořené po rodiči).
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
    /// Odkazy a embedy: wikilinky, Markdown odkazy na soubory ve vaultu a Markdown obrázky.
    pub links: Vec<Link>,
    /// Tagy z textu i z frontmatteru.
    pub tags: Vec<Tag>,
    pub tasks: Vec<Task>,
    /// Značky `^id` na konci bloků, cíle odkazů `[[poznámka#^id]]`.
    pub block_ids: Vec<BlockId>,
    /// Odkazy mimo vault (`[text](https://…)`, `<https://…>`, `mailto:`); do indexu nepatří,
    /// editor je otevře v systému (#215).
    pub urls: Vec<ExternalLink>,
}

/// Odkaz mimo vault: adresa a rozsah zápisu v textu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalLink {
    pub url: String,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading(u8),
    BlockQuote,
    CodeBlock { language: Option<String> },
    List { ordered: bool },
    Item,
    Table,
    Rule,
    Html,
    FootnoteDefinition,
    MathBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// `[[cíl]]`
    Wiki,
    /// `![[cíl]]` nebo `![](soubor.png)`
    Embed,
    /// `[text](soubor.md)`
    Markdown,
}

impl LinkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wiki => "wiki",
            Self::Embed => "embed",
            Self::Markdown => "markdown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    /// Cíl bez `#…`; prázdný u odkazu v rámci stejné poznámky (`[[#Nadpis]]`).
    pub target: String,
    pub heading: Option<String>,
    pub block: Option<String>,
    pub alias: Option<String>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    /// Název bez `#`, případně vnořený (`projekt/samar`).
    pub name: String,
    /// Pozice v textu; `None` u tagů z frontmatteru.
    pub range: Option<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockId {
    pub id: String,
    pub range: Range<usize>,
}

pub(crate) fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_MATH
}

/// Jen frontmatter poznámky, bez rozboru zbytku; levné i pro velké poznámky.
pub fn frontmatter_of(text: &str) -> Option<Frontmatter> {
    frontmatter::split(text).map(|(frontmatter, _)| frontmatter)
}

/// Jazyky ohrazených bloků, jejichž obsah je text poznámky s odkazy `[[…]]` a tagy.
pub const LINKED_BLOCKS: &[&str] = &["columns", "map", "timeline"];

/// Rozparsuje poznámku. Nikdy neselže: rozbitý frontmatter se vloží s chybou, zbytek se parsuje dál.
pub fn parse(text: &str) -> Document {
    let mut doc = Document::default();
    let body_start = frontmatter::split(text).map_or(0, |(fm, end)| {
        doc.frontmatter = Some(fm);
        end
    });
    let body = &text[body_start..];
    let shift = |r: Range<usize>| r.start + body_start..r.end + body_start;

    // Úseky, kde se nehledají wikilinky ani tagy (kód, HTML, matematika).
    let mut skip: Vec<Range<usize>> = Vec::new();
    let mut heading_text: Option<(u8, String, Range<usize>)> = None;
    let mut items: Vec<Option<usize>> = Vec::new();

    for (event, range) in Parser::new_ext(body, options()).into_offset_iter() {
        let range = shift(range);
        match event {
            Event::Start(tag) => {
                match &tag {
                    MdTag::Heading { level, .. } => {
                        heading_text = Some((*level as u8, String::new(), range.clone()));
                    }
                    MdTag::Item => {
                        let parent = items.iter().rev().find_map(|t| *t);
                        let mut task = task::parse_item(text, range.clone(), items.len(), parent);
                        if let Some(task) = &mut task {
                            task.heading = doc.headings.last().map(|h| h.text.clone());
                        }
                        items.push(task.as_ref().map(|_| doc.tasks.len()));
                        doc.tasks.extend(task);
                    }
                    MdTag::Link {
                        dest_url,
                        link_type,
                        ..
                    } => {
                        if *link_type == pulldown_cmark::LinkType::Email {
                            doc.urls.push(ExternalLink {
                                url: format!("mailto:{dest_url}"),
                                range: range.clone(),
                            });
                        } else if is_external(dest_url) {
                            doc.urls.push(ExternalLink {
                                url: dest_url.to_string(),
                                range: range.clone(),
                            });
                        } else {
                            doc.links
                                .extend(inline::markdown_link(dest_url, false, range.clone()));
                        }
                    }
                    MdTag::Image { dest_url, .. } => {
                        doc.links
                            .extend(inline::markdown_link(dest_url, true, range.clone()));
                    }
                    // Bloky s textem poznámky (sloupce, mapa, časová osa) obsahují běžné odkazy
                    // a tagy, proto se z hledání nevyřazují (#134).
                    MdTag::CodeBlock(CodeBlockKind::Fenced(info))
                        if info
                            .split_whitespace()
                            .next()
                            .is_some_and(|lang| LINKED_BLOCKS.contains(&lang)) => {}
                    MdTag::HtmlBlock | MdTag::CodeBlock(_) => skip.push(range.clone()),
                    _ => {}
                }
                if let Some(kind) = block_kind(&tag) {
                    doc.blocks.push(Block { kind, range });
                }
            }
            Event::End(TagEnd::Item) => {
                items.pop();
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, text, range)) = heading_text.take() {
                    doc.headings.push(Heading {
                        level,
                        text: text.trim().to_owned(),
                        range,
                    });
                }
            }
            Event::Text(t) => {
                if let Some((_, text, _)) = &mut heading_text {
                    text.push_str(&t);
                }
            }
            Event::Code(t) => {
                if let Some((_, text, _)) = &mut heading_text {
                    text.push_str(&t);
                }
                skip.push(range);
            }
            Event::Rule => doc.blocks.push(Block {
                kind: BlockKind::Rule,
                range,
            }),
            Event::InlineHtml(_)
            | Event::Html(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_) => {
                skip.push(range);
            }
            _ => {}
        }
    }
    let comments = inline::comment_ranges(text, body_start, &skip);
    skip.extend(comments);
    inline::scan(text, body_start, &mut skip, &mut doc);
    if let Some(fm) = &doc.frontmatter {
        doc.tags.extend(fm.tags());
    }
    doc
}

fn block_kind(tag: &MdTag) -> Option<BlockKind> {
    Some(match tag {
        MdTag::Paragraph => BlockKind::Paragraph,
        MdTag::Heading { level, .. } => BlockKind::Heading(*level as u8),
        MdTag::BlockQuote(_) => BlockKind::BlockQuote,
        MdTag::CodeBlock(kind) => BlockKind::CodeBlock {
            language: match kind {
                CodeBlockKind::Fenced(info) => info.split_whitespace().next().map(str::to_owned),
                CodeBlockKind::Indented => None,
            },
        },
        MdTag::List(start) => BlockKind::List {
            ordered: start.is_some(),
        },
        MdTag::Item => BlockKind::Item,
        MdTag::Table(_) => BlockKind::Table,
        MdTag::HtmlBlock => BlockKind::Html,
        MdTag::FootnoteDefinition(_) => BlockKind::FootnoteDefinition,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
