//! Poznámka jako PDF: události se převedou na zdroj typstu a ten se vysází (`typst-pdf`).
//!
//! Text jde do zdroje jen jako řetězcové literály (`#"…"`), takže žádný znak z poznámky nemůže
//! změnit význam okolní sazby. Obrázky a diagramy jsou virtuální soubory světa typstu, z disku
//! se nic nečte. Fonty jsou vestavěné (`typst-assets`). Vzorce převádí na typst `typst_math`.

use std::collections::HashMap;
use std::fmt::Write as _;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, LinkType, Tag, TagEnd};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

use super::html::text_of;
use super::typst_math;
use super::{
    CALLOUT, CALLOUT_END, CALLOUT_FOLDED, ExportError, Images, MARK_CLOSE, MARK_OPEN, callout_at,
    callout_color, callout_default_title, embed_width, events, image_extension, image_target,
    paper_theme, prepare,
};
use crate::mermaid;

/// Úvod dokumentu: papír, písmo a vzhled bloků.
const SETUP: &str = r##"
#set page(paper: "a4", margin: (x: 2.2cm, y: 2.4cm), numbering: "1")
#set text(font: ("Libertinus Serif", "New Computer Modern"), size: 11pt, lang: "cs")
#set par(leading: 0.65em, spacing: 1.1em)
#show raw: set text(font: "DejaVu Sans Mono", size: 9pt)
#show raw.where(block: true): block.with(fill: luma(245), inset: 8pt, radius: 3pt, width: 100%)
#show raw.where(block: false): box.with(fill: luma(242), inset: (x: 2pt), outset: (y: 2pt), radius: 2pt)
#show heading: set block(above: 1.3em, below: 0.7em)
#show link: set text(fill: rgb("#1a5fb4"))
#set table(stroke: 0.5pt + luma(160), inset: 5pt)
#let samar-task(done) = box(width: 0.75em, height: 0.75em, stroke: 0.6pt, baseline: 0.05em, fill: if done { luma(90) } else { none })
"##;

/// Zdroj typstu pro poznámku a virtuální soubory, na které odkazuje (obrázky, diagramy).
pub fn to_typst(
    markdown: &str,
    title: &str,
    images: Images<'_>,
) -> (String, Vec<(String, Vec<u8>)>) {
    let prepared = prepare(markdown);
    let source = events(&prepared);
    let mut writer = Writer::new(images);
    let body_events: Vec<Event<'_>> = writer.take_footnotes(&source);
    writer.write(&body_events);
    let mut out = String::new();
    out.push_str(typst_math::PRELUDE);
    out.push_str(SETUP);
    let _ = writeln!(out, "#set document(title: {})", string(title));
    out.push('\n');
    out.push_str(&writer.out);
    (out, writer.files)
}

/// Vysází poznámku do PDF.
pub fn to_pdf(markdown: &str, title: &str, images: Images<'_>) -> Result<Vec<u8>, ExportError> {
    let (source, files) = to_typst(markdown, title, images);
    let world = ExportWorld::new(source, files)?;
    let compiled = typst::compile::<PagedDocument>(&world);
    let document = compiled.output.map_err(|errors| messages(&errors))?;
    typst_pdf::pdf(&document, &typst_pdf::PdfOptions::default()).map_err(|errors| messages(&errors))
}

fn messages(errors: &[typst::diag::SourceDiagnostic]) -> ExportError {
    ExportError(
        errors
            .iter()
            .map(|e| e.message.to_string())
            .collect::<Vec<_>>()
            .join("; "),
    )
}

/// Řetězcový literál typstu.
fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            CALLOUT | CALLOUT_END | CALLOUT_FOLDED => {}
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Writer<'i, 'e> {
    images: Images<'i>,
    out: String,
    files: Vec<(String, Vec<u8>)>,
    /// Definice poznámek pod čarou podle návěští.
    footnotes: HashMap<String, Vec<Event<'e>>>,
    /// Co zapsat na konci otevřených značek (v pořadí otevření).
    closers: Vec<&'static str>,
    /// Text, který se zapíše jedním literálem (pulldown-cmark ho dělí na kousky).
    pending: String,
    /// Otevřená zvýraznění `==…==` (cizí `</mark>` v HTML poznámky nesmí nic zavřít).
    marks: usize,
}

impl<'i, 'e> Writer<'i, 'e> {
    fn new(images: Images<'i>) -> Self {
        Self {
            images,
            out: String::new(),
            files: Vec::new(),
            footnotes: HashMap::new(),
            closers: Vec::new(),
            pending: String::new(),
            marks: 0,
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
                        self.footnotes.insert(label, content);
                    }
                }
                (Some((_, content)), other) => content.push(other.clone()),
                (None, other) => body.push(other.clone()),
            }
        }
        body
    }

    fn push(&mut self, text: &str) {
        self.flush();
        self.out.push_str(text);
    }

    fn text(&mut self, text: &str) {
        self.pending.push_str(text);
    }

    /// Zapíše čekající text jako jeden řetězcový literál.
    fn flush(&mut self) {
        if !self.pending.is_empty() {
            let literal = string(&self.pending);
            self.pending.clear();
            self.out.push('#');
            self.out.push_str(&literal);
        }
    }

    fn open(&mut self, open: &str, close: &'static str) {
        self.push(open);
        self.closers.push(close);
    }

    fn close(&mut self) {
        if let Some(close) = self.closers.pop() {
            self.push(close);
        }
    }

    fn write(&mut self, events: &[Event<'e>]) {
        let mut i = 0;
        while i < events.len() {
            i = self.event(events, i);
        }
        self.flush();
    }

    /// Zapíše událost na indexu `i`; vrací index další nezpracované.
    fn event(&mut self, events: &[Event<'e>], i: usize) -> usize {
        match &events[i] {
            Event::Start(tag) => return self.start(events, i, tag),
            Event::End(_) => self.close(),
            Event::Text(text) => self.text(text),
            Event::Code(code) => {
                let literal = string(code);
                self.push(&format!("#raw({literal})"));
            }
            Event::InlineMath(latex) => self.math(latex, false),
            Event::DisplayMath(latex) => self.math(latex, true),
            Event::InlineHtml(html) | Event::Html(html) => match html.as_ref() {
                MARK_OPEN => {
                    self.marks += 1;
                    self.push("#highlight(fill: rgb(\"#fff2a8\"))[");
                }
                MARK_CLOSE if self.marks > 0 => {
                    self.marks -= 1;
                    self.push("]");
                }
                tag if is_line_break(tag) => self.push("#linebreak()"),
                // Ostatní HTML se do PDF nepřenáší.
                _ => {}
            },
            Event::SoftBreak => self.push(" "),
            Event::HardBreak => self.push("#linebreak()"),
            Event::Rule => self.push("\n#line(length: 100%, stroke: 0.5pt + luma(160))\n\n"),
            Event::FootnoteReference(label) => {
                if let Some(content) = self.footnotes.remove(label.as_ref()) {
                    self.push("#footnote[");
                    let inner = strip_paragraphs(&content);
                    self.write(&inner);
                    self.push("]");
                }
            }
            Event::TaskListMarker(done) => {
                self.push(if *done {
                    "#samar-task(true) "
                } else {
                    "#samar-task(false) "
                });
            }
        }
        i + 1
    }

    fn start(&mut self, events: &[Event<'e>], i: usize, tag: &Tag<'e>) -> usize {
        match tag {
            Tag::Paragraph => self.open("", "\n\n"),
            Tag::Heading { level, .. } => {
                let level = heading_level(*level);
                self.open(&format!("\n#heading(level: {level})["), "]\n\n");
            }
            Tag::BlockQuote(_) => {
                if let Some((kind, title, end)) = callout_at(events, i) {
                    let color = callout_color(&kind);
                    self.push(&format!(
                        "\n#block(width: 100%, fill: luma(247), inset: (x: 10pt, y: 8pt), \
                         stroke: (left: 3pt + rgb(\"{color}\")))[#strong["
                    ));
                    let inline = &events[i + 3..end];
                    if title.trim().is_empty() && inline.is_empty() {
                        self.text(&callout_default_title(&kind));
                    } else {
                        self.text(title);
                        self.write(inline);
                    }
                    self.push("]\n\n");
                    self.closers.push("]\n\n");
                    return end + 1;
                }
                self.open(
                    "\n#block(width: 100%, inset: (left: 10pt, y: 2pt), stroke: (left: 2pt + luma(170)))[",
                    "]\n\n",
                );
            }
            Tag::CodeBlock(kind) => {
                let end = (i..events.len())
                    .find(|j| matches!(events[*j], Event::End(TagEnd::CodeBlock)))
                    .unwrap_or(events.len() - 1);
                let code = text_of(&events[i + 1..end]);
                let lang = match kind {
                    CodeBlockKind::Fenced(lang) => lang.split_whitespace().next().unwrap_or(""),
                    CodeBlockKind::Indented => "",
                };
                if lang.eq_ignore_ascii_case("mermaid") && self.diagram(&code) {
                    return end + 1;
                }
                let code = code.strip_suffix('\n').unwrap_or(&code);
                let lang_arg = if lang.is_empty() {
                    String::new()
                } else {
                    format!(", lang: {}", string(lang))
                };
                self.push(&format!(
                    "\n#raw(block: true{lang_arg}, {})\n\n",
                    string(code)
                ));
                return end + 1;
            }
            Tag::List(Some(start)) => self.open(&format!("\n#enum(start: {start}, "), ")\n\n"),
            // Seznam úkolů má místo odrážky zaškrtávací políčko.
            Tag::List(None)
                if matches!(events.get(i + 1), Some(Event::Start(Tag::Item)))
                    && events
                        .get(i + 2..i + 4)
                        .unwrap_or_default()
                        .iter()
                        .take_while(|e| {
                            matches!(e, Event::Start(Tag::Paragraph) | Event::TaskListMarker(_))
                        })
                        .any(|e| matches!(e, Event::TaskListMarker(_))) =>
            {
                self.open("\n#list(marker: [], ", ")\n\n")
            }
            Tag::List(None) => self.open("\n#list(", ")\n\n"),
            Tag::Item => self.open("[", "], "),
            Tag::Table(alignments) => {
                let columns = alignments.len().max(1);
                let align: Vec<&str> = alignments.iter().map(|a| alignment(*a)).collect();
                self.open(
                    &format!(
                        "\n#table(columns: {columns}, align: ({},), ",
                        align.join(", ")
                    ),
                    ")\n\n",
                );
            }
            Tag::TableHead => self.open("table.header(", "), "),
            Tag::TableRow => self.open("", ""),
            Tag::TableCell => self.open("[", "], "),
            Tag::Emphasis => self.open("#emph[", "]"),
            Tag::Strong => self.open("#strong[", "]"),
            Tag::Strikethrough => self.open("#strike[", "]"),
            Tag::Superscript => self.open("#super[", "]"),
            Tag::Subscript => self.open("#sub[", "]"),
            Tag::Link {
                link_type: LinkType::WikiLink { .. },
                ..
            } => self.open("#text(fill: rgb(\"#1a5fb4\"))[", "]"),
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                let url = if *link_type == LinkType::Email {
                    format!("mailto:{dest_url}")
                } else {
                    dest_url.to_string()
                };
                if url.starts_with('#') || url.is_empty() || !super::safe_link(&url) {
                    self.open("#text(fill: rgb(\"#1a5fb4\"))[", "]");
                } else {
                    self.open(&format!("#link({})[", string(&url)), "]");
                }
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
            Tag::FootnoteDefinition(_) | Tag::HtmlBlock | Tag::MetadataBlock(_) => {
                self.open("", "");
            }
            Tag::DefinitionList | Tag::DefinitionListTitle | Tag::DefinitionListDefinition => {
                self.open("", "\n\n")
            }
        }
        i + 1
    }

    fn math(&mut self, latex: &str, display: bool) {
        match typst_math::latex_to_typst(latex) {
            Ok(typst) => {
                let body = typst_math::unwrap_aligned(&typst);
                if display {
                    self.push(&format!(" $ {body} $ "));
                } else {
                    self.push(&format!("${body}$"));
                }
            }
            Err(_) => {
                let literal = string(latex);
                self.push(&format!("#raw({literal})"));
            }
        }
    }

    /// Diagram mermaid jako SVG soubor; `false`, když se nepodařil (zůstane zdroj).
    fn diagram(&mut self, source: &str) -> bool {
        let Ok(diagram) = mermaid::render_svg(source, &paper_theme()) else {
            return false;
        };
        let name = format!("samar-diagram-{}.svg", self.files.len());
        // 1 px SVG = 0,75 pt; široký diagram se zmenší na šířku stránky.
        let width_pt = diagram.width * 0.75;
        let width = if width_pt > 450.0 {
            "100%".to_owned()
        } else {
            format!("{width_pt:.1}pt")
        };
        self.push(&format!(
            "\n#align(center)[#image({}, width: {width})]\n\n",
            string(&name)
        ));
        self.files.push((name, diagram.svg.into_bytes()));
        true
    }

    fn image(&mut self, target: &str, alt: &str) {
        let found = image_extension(target)
            .filter(|ext| ext != "bmp")
            .and_then(|_| (self.images)(target));
        let Some(image) = found else {
            // Obrázek z internetu, vložená poznámka nebo chybějící soubor: aspoň název.
            let label = if alt.trim().is_empty() || embed_width(alt).is_some() {
                target
            } else {
                alt
            };
            self.push("#text(fill: luma(110))[");
            self.text(&format!("[{label}]"));
            self.push("]");
            return;
        };
        let name = format!("samar-image-{}.{}", self.files.len(), image.extension);
        // Šířka z `![[obr.png|300]]` je v pixelech (1 px = 0,75 pt); jinak přirozená velikost,
        // kterou typst sám omezí šířkou stránky.
        let width = embed_width(alt).map_or_else(
            || "auto".to_owned(),
            |w| format!("{:.1}pt", f64::from(w) * 0.75),
        );
        self.push(&format!("#image({}, width: {width})", string(&name)));
        self.files.push((name, image.bytes));
    }
}

/// Obsah poznámky pod čarou bez odstavců (vkládá se do textu).
fn strip_paragraphs<'e>(events: &[Event<'e>]) -> Vec<Event<'e>> {
    let mut out = Vec::with_capacity(events.len());
    let mut first = true;
    for event in events {
        match event {
            Event::Start(Tag::Paragraph) => {
                if !first {
                    out.push(Event::HardBreak);
                }
                first = false;
            }
            Event::End(TagEnd::Paragraph) => {}
            other => out.push(other.clone()),
        }
    }
    out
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

fn alignment(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Center => "center",
        Alignment::Right => "right",
        Alignment::None | Alignment::Left => "left",
    }
}

/// Svět typstu pro export: jeden zdrojový soubor a virtuální obrázky.
pub(super) struct ExportWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    id: FileId,
    source: Source,
    files: HashMap<String, Bytes>,
}

impl ExportWorld {
    pub(super) fn new(text: String, files: Vec<(String, Vec<u8>)>) -> Result<Self, ExportError> {
        let fonts = export_fonts();
        let path = VirtualPath::new("poznamka.typ").map_err(|e| ExportError(e.to_string()))?;
        let id = RootedPath::new(VirtualRoot::Project, path).intern();
        Ok(Self {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(fonts.iter())),
            fonts: fonts.to_vec(),
            id,
            source: Source::new(id, text),
            files: files
                .into_iter()
                .map(|(name, bytes)| (name, Bytes::new(bytes)))
                .collect(),
        })
    }
}

impl World for ExportWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.id
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.id {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotFound(id.vpath().get_without_slash().into()))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let name = id.vpath().get_without_slash();
        self.files
            .get(name)
            .cloned()
            .ok_or_else(|| FileError::NotFound(name.into()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// Vestavěné fonty typstu, načtené jednou za běh.
fn export_fonts() -> &'static [Font] {
    use std::sync::OnceLock;
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    FONTS.get_or_init(|| {
        typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect()
    })
}
