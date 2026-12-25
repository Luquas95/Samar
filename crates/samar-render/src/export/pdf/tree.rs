//! Strom bloků poznámky: z událostí `pulldown-cmark` vznikne dokument s hotovými styly, obrázky
//! a vzorci. Rozvržení už do Markdownu nevidí.

use std::collections::HashMap;
use std::rc::Rc;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, LinkType, Tag, TagEnd};

use super::Rgb;
use super::picture::{self, Picture};
use crate::export::html::text_of;
use crate::export::{
    CALLOUT, CALLOUT_END, CALLOUT_FOLDED, Images, MARK_CLOSE, MARK_OPEN, callout_at, callout_color,
    callout_default_title, embed_width, events, image_extension, image_target, prepare, safe_link,
};
use crate::math::{self, Formula, MathStyle};

/// Velikost písma textu v bodech; vzorce se sázejí v ní a jinde se jen zvětší nebo zmenší.
pub(super) const BASE: f32 = 11.0;
/// Nejhlubší vnoření citací a seznamů; hlubší obsah zůstane na poslední úrovni. Rozvržení je
/// rekurzivní a tisíce `>` za sebou by přetekly zásobník.
const MAX_DEPTH: usize = 32;
/// Znak, na jehož místo `parley` vkládá vzorce a obrázky; v textu poznámky ho nahradí `�`.
pub(super) const OBJECT: char = '\u{fffc}';

const LINK: Rgb = [0x1a, 0x5f, 0xb4];
const FAINT: Rgb = [110, 110, 110];

/// Poznámka připravená k rozvržení.
#[derive(Debug, Default)]
pub(super) struct Note {
    pub(super) blocks: Vec<Block>,
    /// Poznámky pod čarou v pořadí odkazů; číslo je pořadí od jedné.
    pub(super) footnotes: Vec<Vec<Block>>,
    /// Adresy odkazů, na které ukazuje [`Style::link`].
    pub(super) links: Vec<String>,
    pub(super) pictures: Vec<Picture>,
}

#[derive(Debug)]
pub(super) enum Block {
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Quote(Vec<Block>),
    Callout {
        color: Rgb,
        title: Vec<Inline>,
        body: Vec<Block>,
    },
    List {
        /// Číslo první položky; `None` = odrážky.
        start: Option<u64>,
        items: Vec<Item>,
    },
    Code {
        language: String,
        source: String,
    },
    Table(Table),
    /// Vzorec na vlastním řádku.
    Formula(Math),
    /// Diagram (index do [`Note::pictures`]).
    Diagram(usize),
    Rule,
}

#[derive(Debug, Default)]
pub(super) struct Item {
    /// Políčko úkolu místo odrážky.
    pub(super) task: Option<bool>,
    /// Položka volného seznamu (s prázdným řádkem) má kolem sebe mezeru.
    pub(super) loose: bool,
    pub(super) blocks: Vec<Block>,
}

pub(super) type Cell = Vec<Inline>;

#[derive(Debug, Default)]
pub(super) struct Table {
    pub(super) align: Vec<Alignment>,
    pub(super) head: Vec<Cell>,
    pub(super) rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Clone)]
pub(super) struct Math {
    pub(super) formula: Rc<Formula>,
    /// Zdroj v LaTeXu jako popis pro čtečky.
    pub(super) latex: String,
}

#[derive(Debug, Clone)]
pub(super) enum Inline {
    Text(String, Style),
    Break,
    Math(Math),
    /// Blokový vzorec uvnitř odstavce; rozdělí ho na dva.
    Display(Math),
    Image {
        /// Index do [`Note::pictures`].
        picture: usize,
        link: Option<usize>,
    },
    /// Políčko úkolu v číslovaném seznamu, kde odrážku nahrazuje číslo.
    Task(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Shift {
    #[default]
    None,
    Super,
    Sub,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Style {
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) strike: bool,
    pub(super) mark: bool,
    pub(super) code: bool,
    pub(super) shift: Shift,
    /// Jiná barva než barva okolí.
    pub(super) color: Option<Rgb>,
    /// Index do [`Note::links`].
    pub(super) link: Option<usize>,
}

/// Sestaví strom poznámky; obrázky dodává volající.
pub(super) fn build(markdown: &str, images: Images<'_>) -> Note {
    let prepared = prepare(markdown);
    let events = events(&prepared);
    let mut builder = Builder::new(images);
    let body = builder.take_footnotes(&events);
    builder.run(&body);
    builder.note.blocks = builder.finish();
    // Poznámka pod čarou může odkazovat na další, fronta proto během průchodu roste.
    let mut next = 0;
    while let Some(label) = builder.queue.get(next).cloned() {
        next += 1;
        let content = builder.definitions.remove(&label).unwrap_or_default();
        builder.run(&content);
        let blocks = builder.finish();
        builder.note.footnotes.push(blocks);
    }
    builder.note
}

/// Prostý text obsahu (osnova, popisy).
pub(super) fn plain(content: &[Inline]) -> String {
    let mut out = String::new();
    for inline in content {
        match inline {
            Inline::Text(text, style) if style.shift == Shift::None => out.push_str(text),
            Inline::Break => out.push(' '),
            Inline::Math(math) | Inline::Display(math) => out.push_str(&math.latex),
            Inline::Text(..) | Inline::Image { .. } | Inline::Task(_) => {}
        }
    }
    out.trim().to_owned()
}

/// Druh otevřeného bloku.
#[derive(Debug)]
enum Kind {
    Quote,
    Callout {
        color: Rgb,
        title: Vec<Inline>,
    },
    List(Option<u64>),
    Item {
        task: Option<bool>,
        loose: bool,
    },
    /// Příliš hluboké vnoření: obsah připadne rodiči.
    Flat,
}

struct Open {
    kind: Kind,
    blocks: Vec<Block>,
    items: Vec<Item>,
}

struct Builder<'i, 'e> {
    images: Images<'i>,
    note: Note,
    /// Bloky mimo všechny kontejnery.
    root: Vec<Block>,
    stack: Vec<Open>,
    /// Rozepsaný odstavec, nadpis nebo buňka.
    line: Vec<Inline>,
    /// Styly otevřených značek v textu; poslední platí.
    styles: Vec<Style>,
    /// Otevřená zvýraznění `==…==` (cizí `</mark>` v HTML poznámky nesmí nic zavřít).
    marks: usize,
    table: Table,
    row: Vec<Cell>,
    definitions: HashMap<String, Vec<Event<'e>>>,
    /// Návěští použitých poznámek pod čarou v pořadí čísel.
    queue: Vec<String>,
    /// Načtené obrázky podle cíle, šířky a popisu, ať se stejný soubor nečte znovu.
    known: HashMap<(String, Option<u32>, String), Option<usize>>,
}

impl<'i, 'e> Builder<'i, 'e> {
    fn new(images: Images<'i>) -> Self {
        Self {
            images,
            note: Note::default(),
            root: Vec::new(),
            stack: Vec::new(),
            line: Vec::new(),
            styles: Vec::new(),
            marks: 0,
            table: Table::default(),
            row: Vec::new(),
            definitions: HashMap::new(),
            queue: Vec::new(),
            known: HashMap::new(),
        }
    }

    /// Vyjme definice poznámek pod čarou; vrátí zbytek událostí.
    fn take_footnotes(&mut self, events: &[Event<'e>]) -> Vec<Event<'e>> {
        let mut body = Vec::with_capacity(events.len());
        let mut current: Option<(String, Vec<Event<'e>>)> = None;
        let mut depth = 0usize;
        for event in events {
            match (&mut current, event) {
                (None, Event::Start(Tag::FootnoteDefinition(label))) => {
                    current = Some((label.to_string(), Vec::new()));
                    depth = 1;
                }
                (Some(_), Event::Start(Tag::FootnoteDefinition(_))) => depth += 1,
                (Some(_), Event::End(TagEnd::FootnoteDefinition)) => {
                    depth -= 1;
                    if depth == 0
                        && let Some((label, content)) = current.take()
                    {
                        self.definitions.insert(label, content);
                    }
                }
                (Some((_, content)), other) => content.push(other.clone()),
                (None, other) => body.push(other.clone()),
            }
        }
        body
    }

    fn run(&mut self, events: &[Event<'e>]) {
        let mut i = 0;
        while i < events.len() {
            i = self.event(events, i);
        }
    }

    /// Uzavře, co zůstalo otevřené, a vrátí hotové bloky.
    fn finish(&mut self) -> Vec<Block> {
        self.flush();
        while !self.stack.is_empty() {
            self.close();
        }
        self.styles.clear();
        self.marks = 0;
        std::mem::take(&mut self.root)
    }

    fn style(&self) -> Style {
        let style = self.styles.last().copied().unwrap_or_default();
        Style {
            mark: self.marks > 0,
            ..style
        }
    }

    fn push_style(&mut self, change: impl FnOnce(&mut Style)) {
        let mut style = self.styles.last().copied().unwrap_or_default();
        change(&mut style);
        self.styles.push(style);
    }

    fn text(&mut self, text: &str, style: Style) {
        let text: String = text
            .chars()
            .filter(|c| !matches!(*c, CALLOUT | CALLOUT_END | CALLOUT_FOLDED | '\r'))
            .map(|c| match c {
                OBJECT => char::REPLACEMENT_CHARACTER,
                c if c.is_control() => ' ',
                c => c,
            })
            .collect();
        if text.is_empty() {
            return;
        }
        match self.line.last_mut() {
            Some(Inline::Text(last, same)) if *same == style => last.push_str(&text),
            _ => self.line.push(Inline::Text(text, style)),
        }
    }

    fn push(&mut self, block: Block) {
        match self.stack.last_mut() {
            Some(open) => open.blocks.push(block),
            None => self.root.push(block),
        }
    }

    /// Rozepsaný text uzavře jako odstavec; blokové vzorce a obrázky v něm dostanou vlastní blok.
    fn flush(&mut self) {
        let mut part = Vec::new();
        for inline in std::mem::take(&mut self.line) {
            match inline {
                Inline::Display(math) => {
                    self.paragraph(std::mem::take(&mut part));
                    self.push(Block::Formula(math));
                }
                Inline::Image { .. } => {
                    self.paragraph(std::mem::take(&mut part));
                    self.paragraph(vec![inline]);
                }
                _ => part.push(inline),
            }
        }
        self.paragraph(part);
    }

    fn paragraph(&mut self, content: Vec<Inline>) {
        let content = trimmed(content);
        if !content.is_empty() {
            self.push(Block::Paragraph(content));
        }
    }

    /// Rozepsaný text pro nadpis, titulek nebo buňku, kde se blokový vzorec vejde do řádku.
    fn take_line(&mut self) -> Vec<Inline> {
        let mut out = Vec::new();
        for inline in std::mem::take(&mut self.line) {
            match inline {
                Inline::Display(math) => out.push(Inline::Math(math)),
                Inline::Image { .. } => {
                    out = trimmed(out);
                    if !out.is_empty() {
                        out.push(Inline::Break);
                    }
                    out.extend([inline, Inline::Break]);
                }
                other => out.push(other),
            }
        }
        trimmed(out)
    }

    fn open(&mut self, kind: Kind) {
        self.flush();
        let kind = if self.stack.len() < MAX_DEPTH {
            kind
        } else {
            Kind::Flat
        };
        self.stack.push(Open {
            kind,
            blocks: Vec::new(),
            items: Vec::new(),
        });
    }

    fn close(&mut self) {
        self.flush();
        let Some(Open {
            kind,
            blocks,
            mut items,
        }) = self.stack.pop()
        else {
            return;
        };
        match kind {
            Kind::Quote => self.push(Block::Quote(blocks)),
            Kind::Callout { color, title } => self.push(Block::Callout {
                color,
                title,
                body: blocks,
            }),
            Kind::List(start) => {
                if !blocks.is_empty() {
                    items.push(Item {
                        blocks,
                        ..Item::default()
                    });
                }
                self.push(Block::List { start, items });
            }
            Kind::Item { task, loose } => {
                if let Some(list) = self.stack.last_mut() {
                    list.items.push(Item {
                        task,
                        loose,
                        blocks,
                    });
                }
            }
            Kind::Flat => blocks.into_iter().for_each(|block| self.push(block)),
        }
    }

    /// Zpracuje událost na indexu `i`; vrací index další nezpracované.
    fn event(&mut self, events: &[Event<'e>], i: usize) -> usize {
        match &events[i] {
            Event::Start(tag) => return self.start(events, i, tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(text, self.style()),
            Event::Code(code) => {
                let style = self.style();
                self.text(
                    code,
                    Style {
                        code: true,
                        ..style
                    },
                );
            }
            Event::InlineMath(latex) => self.math(latex, false),
            Event::DisplayMath(latex) => self.math(latex, true),
            Event::InlineHtml(html) | Event::Html(html) => match html.as_ref() {
                MARK_OPEN => self.marks += 1,
                MARK_CLOSE => self.marks = self.marks.saturating_sub(1),
                tag if is_line_break(tag) => self.line.push(Inline::Break),
                // Ostatní HTML se do PDF nepřenáší.
                _ => {}
            },
            Event::SoftBreak => self.text(" ", self.style()),
            Event::HardBreak => self.line.push(Inline::Break),
            Event::Rule => {
                self.flush();
                self.push(Block::Rule);
            }
            Event::FootnoteReference(label) => self.footnote(label),
            Event::TaskListMarker(done) => {
                let numbered = self.stack.iter().rev().find_map(|open| match open.kind {
                    Kind::List(start) => Some(start.is_some()),
                    _ => None,
                });
                match self.stack.last_mut().map(|open| &mut open.kind) {
                    Some(Kind::Item { task, .. }) if numbered == Some(false) => *task = Some(*done),
                    _ => {
                        self.line.push(Inline::Task(*done));
                        self.text(" ", Style::default());
                    }
                }
            }
        }
        i + 1
    }

    fn start(&mut self, events: &[Event<'e>], i: usize, tag: &Tag<'e>) -> usize {
        match tag {
            Tag::Paragraph => {
                self.flush();
                if let Some(Open {
                    kind: Kind::Item { loose, .. },
                    ..
                }) = self.stack.last_mut()
                {
                    *loose = true;
                }
            }
            Tag::Heading { .. }
            | Tag::HtmlBlock
            | Tag::MetadataBlock(_)
            | Tag::FootnoteDefinition(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition => self.flush(),
            Tag::BlockQuote(_) => {
                if let Some((kind, title, end)) = callout_at(events, i) {
                    self.flush();
                    let inline = &events[i + 3..end];
                    if title.trim().is_empty() && inline.is_empty() {
                        self.text(&callout_default_title(&kind), Style::default());
                    } else {
                        self.text(title, self.style());
                        self.run(inline);
                    }
                    let title = self.take_line();
                    self.marks = 0;
                    self.open(Kind::Callout {
                        color: rgb(callout_color(&kind)),
                        title,
                    });
                    return end + 1;
                }
                self.open(Kind::Quote);
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let end = (i..events.len())
                    .find(|j| matches!(events[*j], Event::End(TagEnd::CodeBlock)))
                    .unwrap_or(events.len() - 1);
                let source = text_of(&events[i + 1..end]);
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or(""),
                    CodeBlockKind::Indented => "",
                };
                let diagram = language
                    .eq_ignore_ascii_case("mermaid")
                    .then(|| picture::diagram(&source))
                    .flatten();
                let block = match diagram {
                    Some(picture) => {
                        self.note.pictures.push(picture);
                        Block::Diagram(self.note.pictures.len() - 1)
                    }
                    None => Block::Code {
                        language: language.to_owned(),
                        source: source.strip_suffix('\n').unwrap_or(&source).to_owned(),
                    },
                };
                self.push(block);
                return end + 1;
            }
            Tag::List(start) => self.open(Kind::List(*start)),
            Tag::Item => self.open(Kind::Item {
                task: None,
                loose: false,
            }),
            Tag::Table(align) => {
                self.flush();
                self.table = Table {
                    align: align.clone(),
                    ..Table::default()
                };
            }
            Tag::TableHead | Tag::TableRow => self.row.clear(),
            Tag::TableCell => self.line.clear(),
            Tag::Emphasis => self.push_style(|style| style.italic = true),
            Tag::Strong => self.push_style(|style| style.bold = true),
            Tag::Strikethrough => self.push_style(|style| style.strike = true),
            Tag::Superscript => self.push_style(|style| style.shift = Shift::Super),
            Tag::Subscript => self.push_style(|style| style.shift = Shift::Sub),
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                let url = match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    LinkType::WikiLink { .. } => String::new(),
                    _ => dest_url.to_string(),
                };
                let link =
                    (!url.is_empty() && !url.starts_with('#') && safe_link(&url)).then(|| {
                        self.note.links.push(url);
                        self.note.links.len() - 1
                    });
                self.push_style(|style| {
                    style.color = Some(LINK);
                    style.link = link;
                });
            }
            Tag::Image { dest_url, .. } => {
                let mut depth = 0usize;
                let end = (i..events.len())
                    .find(|j| match events[*j] {
                        Event::Start(Tag::Image { .. }) => {
                            depth += 1;
                            false
                        }
                        Event::End(TagEnd::Image) => {
                            depth -= 1;
                            depth == 0
                        }
                        _ => false,
                    })
                    .unwrap_or(events.len() - 1);
                let alt = text_of(&events[i + 1..end]);
                self.image(image_target(dest_url), &alt);
                return end + 1;
            }
        }
        i + 1
    }

    fn end(&mut self, tag: &TagEnd) {
        match tag {
            TagEnd::Paragraph
            | TagEnd::HtmlBlock
            | TagEnd::MetadataBlock(_)
            | TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition => self.flush(),
            TagEnd::Heading(level) => {
                let content = self.take_line();
                if !content.is_empty() {
                    self.push(Block::Heading {
                        level: heading_level(*level),
                        content,
                    });
                }
            }
            TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item => self.close(),
            TagEnd::Table => {
                let table = std::mem::take(&mut self.table);
                self.push(Block::Table(table));
            }
            TagEnd::TableHead => self.table.head = std::mem::take(&mut self.row),
            TagEnd::TableRow => {
                let row = std::mem::take(&mut self.row);
                self.table.rows.push(row);
            }
            TagEnd::TableCell => {
                let cell = self.take_line();
                self.row.push(cell);
            }
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link => {
                self.styles.pop();
            }
            // Bloky kódu a obrázky zpracuje celé `start`.
            TagEnd::CodeBlock | TagEnd::Image => {}
        }
    }

    fn footnote(&mut self, label: &str) {
        let known = self.queue.iter().position(|known| known == label);
        let index = known.or_else(|| {
            self.definitions.contains_key(label).then(|| {
                self.queue.push(label.to_owned());
                self.queue.len() - 1
            })
        });
        if let Some(index) = index {
            let style = Style {
                shift: Shift::Super,
                ..self.style()
            };
            self.text(&(index + 1).to_string(), style);
        }
    }

    /// Vysází vzorec; vadný zůstane v textu jako kód.
    fn math(&mut self, latex: &str, display: bool) {
        let style = MathStyle {
            display,
            size: BASE,
            color: [0, 0, 0],
        };
        match math::formula(latex, style) {
            Ok(formula) => {
                let math = Math {
                    formula: Rc::new(formula),
                    latex: latex.trim().to_owned(),
                };
                self.line.push(if display {
                    Inline::Display(math)
                } else {
                    Inline::Math(math)
                });
            }
            Err(_) => {
                let style = self.style();
                self.text(
                    latex.trim(),
                    Style {
                        code: true,
                        ..style
                    },
                );
            }
        }
    }

    fn image(&mut self, target: &str, alt: &str) {
        let width = embed_width(alt);
        let label = if alt.trim().is_empty() || width.is_some() {
            target
        } else {
            alt
        };
        let key = (target.to_owned(), width, label.to_owned());
        let picture = match self.known.get(&key) {
            Some(known) => *known,
            None => {
                let picture = image_extension(target)
                    .filter(|extension| extension != "bmp")
                    .and_then(|_| (self.images)(target))
                    .and_then(|image| picture::from_vault(image, width, label))
                    .map(|picture| {
                        self.note.pictures.push(picture);
                        self.note.pictures.len() - 1
                    });
                self.known.insert(key, picture);
                picture
            }
        };
        let style = self.style();
        match picture {
            Some(picture) => self.line.push(Inline::Image {
                picture,
                link: style.link,
            }),
            // Obrázek z internetu, vložená poznámka, chybějící nebo vadný soubor: aspoň název.
            None => self.text(
                &format!("[{label}]"),
                Style {
                    color: Some(FAINT),
                    ..style
                },
            ),
        }
    }
}

/// Obsah bez mezer a zlomů řádku na krajích.
fn trimmed(mut content: Vec<Inline>) -> Vec<Inline> {
    let blank = |inline: &Inline| match inline {
        Inline::Text(text, _) => text.trim_matches(' ').is_empty(),
        Inline::Break => true,
        _ => false,
    };
    let start = content.iter().take_while(|inline| blank(inline)).count();
    content.drain(..start);
    while content.last().is_some_and(blank) {
        content.pop();
    }
    if let Some(Inline::Text(text, style)) = content.first_mut()
        && !style.code
    {
        text.drain(..text.len() - text.trim_start_matches(' ').len());
    }
    if let Some(Inline::Text(text, style)) = content.last_mut()
        && !style.code
    {
        text.truncate(text.trim_end_matches(' ').len());
    }
    content
}

fn is_line_break(tag: &str) -> bool {
    let tag = tag.trim().to_ascii_lowercase();
    matches!(tag.as_str(), "<br>" | "<br/>" | "<br />")
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// Barva ze zápisu `#rrggbb`.
fn rgb(hex: &str) -> Rgb {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b]
}
