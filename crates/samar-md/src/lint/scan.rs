//! Rozbor textu pro pravidla linteru: bloky podle stejného parseru, jakým Samar poznámky
//! zobrazuje (CommonMark + GFM), a úseky, na které linter nesmí sáhnout (frontmatter, kód,
//! HTML, matematika, komentáře `%%…%%`, wikilinky a embedy).

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};

use crate::{LinkKind, frontmatter, inline, options};

/// Položka seznamu.
#[derive(Debug, Clone)]
pub(super) struct Item {
    pub line: usize,
    /// Bajtový sloupec značky na řádku.
    pub column: usize,
    /// Značka: `-`, `*`, `+` nebo číslo s `.`/`)`.
    pub marker: String,
}

/// Seznam.
#[derive(Debug, Clone)]
pub(super) struct List {
    pub start_line: usize,
    /// Poslední řádek s obsahem (bez prázdných řádků na konci).
    pub end_line: usize,
    pub ordered: bool,
    /// Kolik seznamů ho obklopuje.
    pub nesting: usize,
    /// Všechny obklopující seznamy jsou nečíslované.
    pub parents_unordered: bool,
    /// Leží v poznámce pod čarou.
    pub in_footnote: bool,
    pub items: Vec<Item>,
}

/// Blok s rozsahem řádků (nadpis, tabulka, ohrazený kód).
#[derive(Debug, Clone, Copy)]
pub(super) struct Lines {
    pub start: usize,
    pub end: usize,
}

/// Ohrazený blok kódu.
#[derive(Debug, Clone, Copy)]
pub(super) struct Fence {
    pub open: usize,
    /// Řádek se zavírací značkou (`None` = blok sahá do konce kontejneru).
    pub close: Option<usize>,
}

/// Nadpis.
#[derive(Debug, Clone, Copy)]
pub(super) struct Heading {
    pub lines: Lines,
    pub atx: bool,
}

/// Rozbor textu.
pub(super) struct Analysis<'a> {
    pub text: &'a str,
    pub lines: Vec<&'a str>,
    /// Bajtový začátek každého řádku.
    pub starts: Vec<usize>,
    /// První řádek za frontmatterem.
    pub body_line: usize,
    /// Řádek, na který žádné pravidlo nesahá (frontmatter, kód, HTML, matematika na více
    /// řádků, víceřádkový komentář).
    pub verbatim: Vec<bool>,
    /// Řádek leží ve víceřádkovém komentáři `%%…%%` (bloky v něm se neoddělují).
    pub in_comment: Vec<bool>,
    /// Hloubka citace (`>`) na začátku řádku.
    pub quote_depth: Vec<usize>,
    /// Řádek leží uvnitř položky seznamu.
    pub in_item: Vec<bool>,
    /// Řádek, na kterém pokračuje odstavec zalomením (dvě mezery na konci).
    pub hard_break: Vec<bool>,
    pub headings: Vec<Heading>,
    pub lists: Vec<List>,
    pub tables: Vec<Lines>,
    pub fences: Vec<Fence>,
    /// Bajtové úseky, na které vnořená pravidla nesahají (kód, HTML, matematika, komentáře,
    /// wikilinky a embedy, poznámky pod čarou).
    pub protected: Vec<Range<usize>>,
    /// Úseky prostého textu mimo odkazy (sloučené sousední události `Text`).
    pub text_runs: Vec<Range<usize>>,
    /// Kurzíva a tučné písmo: (úsek, tučné).
    pub emphasis: Vec<(Range<usize>, bool)>,
    /// Úseky kódu v řádku (`` `kód` ``).
    pub code_spans: Vec<Range<usize>>,
    /// Odkazy `[text](adresa)` a `[text][štítek]` (text jde upravit beze změny cíle).
    pub links: Vec<Range<usize>>,
}

impl<'a> Analysis<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut lines: Vec<&str> = text.split('\n').collect();
        // Za posledním zalomením už žádný řádek není.
        if text.ends_with('\n') || text.is_empty() {
            lines.pop();
        }
        let mut starts = Vec::with_capacity(lines.len());
        let mut at = 0;
        for line in &lines {
            starts.push(at);
            at += line.len() + 1;
        }
        let body = frontmatter::split(text).map_or(0, |(_, end)| end);
        let mut analysis = Self {
            text,
            lines,
            starts,
            body_line: 0,
            verbatim: Vec::new(),
            in_comment: Vec::new(),
            quote_depth: Vec::new(),
            in_item: Vec::new(),
            hard_break: Vec::new(),
            headings: Vec::new(),
            lists: Vec::new(),
            tables: Vec::new(),
            fences: Vec::new(),
            protected: Vec::new(),
            text_runs: Vec::new(),
            emphasis: Vec::new(),
            code_spans: Vec::new(),
            links: Vec::new(),
        };
        let count = analysis.lines.len();
        analysis.verbatim = vec![false; count];
        analysis.in_comment = vec![false; count];
        analysis.quote_depth = vec![0; count];
        analysis.in_item = vec![false; count];
        analysis.hard_break = vec![false; count];
        analysis.body_line = if body == 0 { 0 } else { analysis.line_of(body) };
        for line in 0..analysis.body_line.min(count) {
            analysis.verbatim[line] = true;
        }
        analysis.scan(body);
        analysis
    }

    /// Řádek, na kterém leží bajt `offset`.
    pub fn line_of(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1)
    }

    /// Řádky, přes které vede úsek (bez koncového zalomení).
    fn line_span(&self, range: &Range<usize>) -> Lines {
        let start = self.line_of(range.start);
        let last = range.end.max(range.start + 1) - 1;
        Lines {
            start,
            end: self.line_of(last),
        }
    }

    fn mark_verbatim(&mut self, range: &Range<usize>) {
        let span = self.line_span(range);
        for line in span.start..=span.end.min(self.verbatim.len().saturating_sub(1)) {
            self.verbatim[line] = true;
        }
    }

    /// Zasahuje úsek do chráněného místa?
    pub fn is_protected(&self, range: &Range<usize>) -> bool {
        self.protected
            .iter()
            .any(|p| p.start < range.end && range.start < p.end)
    }

    /// Je řádek prázdný (i v citaci: jen `>` a mezery)?
    pub fn is_blank(&self, line: usize) -> bool {
        self.lines
            .get(line)
            .is_some_and(|l| l.chars().all(|c| c.is_whitespace() || c == '>'))
    }

    fn scan(&mut self, body: usize) {
        let source = &self.text[body..];
        let mut skip: Vec<Range<usize>> = Vec::new();
        let mut list_stack: Vec<List> = Vec::new();
        let mut footnote = 0usize;
        let mut link_depth = 0usize;
        let mut heading: Option<(Range<usize>, bool)> = None;
        let mut in_code = false;
        let mut runs: Vec<Range<usize>> = Vec::new();
        for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
            let range = range.start + body..range.end + body;
            match event {
                Event::Start(tag) => match tag {
                    Tag::Heading { .. } => {
                        let atx = self.text[range.clone()].trim_start().starts_with('#');
                        heading = Some((range, atx));
                    }
                    Tag::CodeBlock(kind) => {
                        in_code = true;
                        if let CodeBlockKind::Fenced(_) = kind {
                            let span = self.line_span(&range);
                            let open = span.start;
                            let fence = fence_run(self.lines[open]);
                            let close = (span.end > open
                                && fence.as_deref().is_some_and(|f| {
                                    let last = self.lines[span.end].trim();
                                    let last = last.trim_start_matches(['>', ' ']);
                                    last.starts_with(f) && last.chars().all(|c| f.starts_with(c))
                                }))
                            .then_some(span.end);
                            self.fences.push(Fence { open, close });
                        }
                        self.mark_verbatim(&range);
                        skip.push(range);
                    }
                    Tag::HtmlBlock => {
                        self.mark_verbatim(&range);
                        skip.push(range);
                    }
                    Tag::BlockQuote(_) => {
                        let span = self.line_span(&range);
                        for depth in &mut self.quote_depth[span.start..=span.end] {
                            *depth += 1;
                        }
                    }
                    Tag::List(start) => list_stack.push(List {
                        start_line: self.line_of(range.start),
                        end_line: self.content_end(&range),
                        ordered: start.is_some(),
                        nesting: list_stack.len(),
                        parents_unordered: list_stack.iter().all(|l| !l.ordered),
                        in_footnote: footnote > 0,
                        items: Vec::new(),
                    }),
                    Tag::Item => {
                        // Úsek položky začíná před odsazením značky.
                        let start = range.start
                            + self.text[range.start..]
                                .bytes()
                                .take_while(|b| *b == b' ')
                                .count();
                        let line = self.line_of(start);
                        let column = start - self.starts[line];
                        let rest = &self.text[start..];
                        let marker: String = match rest.chars().next() {
                            Some(c @ ('-' | '*' | '+')) => c.to_string(),
                            _ => rest
                                .chars()
                                .take_while(char::is_ascii_digit)
                                .chain(rest.chars().find(|c| !c.is_ascii_digit()))
                                .collect(),
                        };
                        let span = self.line_span(&range);
                        self.in_item[span.start..=span.end].fill(true);
                        if let Some(list) = list_stack.last_mut() {
                            list.items.push(Item {
                                line,
                                column,
                                marker,
                            });
                        }
                    }
                    Tag::Table(_) => {
                        let start = self.line_of(range.start);
                        let end = self.content_end(&range);
                        self.tables.push(Lines { start, end });
                    }
                    Tag::FootnoteDefinition(_) => footnote += 1,
                    Tag::Emphasis | Tag::Strong => {
                        self.emphasis.push((range, matches!(tag, Tag::Strong)));
                    }
                    Tag::Link { link_type, .. } => {
                        link_depth += 1;
                        if matches!(link_type, LinkType::Inline | LinkType::Reference) {
                            self.links.push(range.clone());
                        }
                        if matches!(link_type, LinkType::Autolink | LinkType::Email) {
                            self.protected.push(range);
                        }
                    }
                    Tag::Image { .. } => link_depth += 1,
                    _ => {}
                },
                Event::End(tag) => match tag {
                    TagEnd::Heading(_) => {
                        if let Some((range, atx)) = heading.take() {
                            let lines = self.line_span(&range);
                            self.headings.push(Heading { lines, atx });
                        }
                    }
                    TagEnd::List(_) => {
                        if let Some(list) = list_stack.pop() {
                            self.lists.push(list);
                        }
                    }
                    TagEnd::CodeBlock => in_code = false,
                    TagEnd::FootnoteDefinition => footnote = footnote.saturating_sub(1),
                    TagEnd::Link | TagEnd::Image => link_depth = link_depth.saturating_sub(1),
                    _ => {}
                },
                Event::Text(_) => {
                    if link_depth == 0 && !in_code {
                        match runs.last_mut() {
                            Some(last) if last.end == range.start => last.end = range.end,
                            _ => runs.push(range),
                        }
                    }
                }
                Event::Code(_) => {
                    self.code_spans.push(range.clone());
                    skip.push(range.clone());
                    self.protected.push(range);
                }
                Event::DisplayMath(_) | Event::Html(_) => {
                    if self.line_span(&range).end > self.line_span(&range).start {
                        self.mark_verbatim(&range);
                    }
                    skip.push(range.clone());
                    self.protected.push(range);
                }
                Event::InlineMath(_) | Event::InlineHtml(_) | Event::FootnoteReference(_) => {
                    skip.push(range.clone());
                    self.protected.push(range);
                }
                Event::HardBreak => {
                    let line = self.line_of(range.start);
                    self.hard_break[line] = true;
                }
                _ => {}
            }
        }
        // Blok `$$` na samostatných řádcích je matematika i s prázdným řádkem uvnitř (Obsidian).
        let mut open: Option<usize> = None;
        for index in self.body_line..self.lines.len() {
            if self.lines[index].trim() != "$$" {
                continue;
            }
            match open.take() {
                Some(start) if !self.verbatim[index] => {
                    self.verbatim[start..=index]
                        .iter_mut()
                        .for_each(|v| *v = true);
                }
                Some(_) => {}
                None if !self.verbatim[index] => open = Some(index),
                None => {}
            }
        }
        // Seznamy v pořadí, v jakém začínají (rodič před vnořeným).
        self.lists
            .sort_by_key(|l| (l.start_line, l.nesting, l.items.first().map(|i| i.column)));
        // Komentáře `%%…%%`: víceřádkové celé beze změny, jednořádkové chráněné.
        for comment in inline::comment_ranges(self.text, body, &skip) {
            let span = self.line_span(&comment);
            if span.end > span.start {
                self.mark_verbatim(&comment);
                for line in span.start..=span.end.min(self.lines.len().saturating_sub(1)) {
                    self.in_comment[line] = true;
                }
            }
            self.protected.push(comment);
        }
        // Wikilinky a embedy (i s `|` v tabulce).
        let doc = crate::parse(self.text);
        for link in doc.links {
            if matches!(link.kind, LinkKind::Wiki | LinkKind::Embed) {
                self.protected.push(link.range);
            }
        }
        self.text_runs = runs;
    }

    /// Poslední řádek bloku s obsahem.
    fn content_end(&self, range: &Range<usize>) -> usize {
        let span = self.line_span(range);
        let mut end = span.end;
        while end > span.start && self.lines[end].trim().is_empty() {
            end -= 1;
        }
        end
    }

    /// Předpona citace na řádku (`> `, `> > `…) pro `depth` úrovní; `None`, když řádek předponu
    /// nemá (líné pokračování).
    pub fn quote_prefix(&self, line: usize) -> Option<&'a str> {
        let depth = self.quote_depth.get(line).copied().unwrap_or(0);
        let text = self.lines.get(line)?;
        quote_prefix_len(text, depth).map(|len| &text[..len])
    }
}

/// Délka předpony citace s `depth` značkami `>` (každá s nejvýš jednou mezerou za sebou).
pub(super) fn quote_prefix_len(line: &str, depth: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut at = 0;
    for _ in 0..depth {
        let mut spaces = 0;
        while bytes.get(at) == Some(&b' ') && spaces < 3 {
            at += 1;
            spaces += 1;
        }
        if bytes.get(at) != Some(&b'>') {
            return None;
        }
        at += 1;
        if bytes.get(at) == Some(&b' ') {
            at += 1;
        }
    }
    Some(at)
}

/// Otevírací značka ohrazeného bloku (```` ``` ```` nebo `~~~`) na řádku.
fn fence_run(line: &str) -> Option<String> {
    let trimmed = line.trim_start_matches([' ', '>', '\t']);
    let trimmed = trimmed.trim_start_matches(|c: char| {
        c.is_ascii_digit() || matches!(c, '-' | '*' | '+' | '.' | ')' | ' ')
    });
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let run: String = trimmed.chars().take_while(|c| *c == first).collect();
    (run.len() >= 3).then_some(run)
}
