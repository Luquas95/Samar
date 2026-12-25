//! Sazba řádků: obsah odstavce vysází `parley` a řádky se převedou na prvky stránky.

use std::ops::Range;

use krilla::text::{GlyphId, KrillaGlyph};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontData, FontStyle, FontWeight, InlineBox, Layout,
    LayoutContext, LineHeight, OverflowWrap, PositionedLayoutItem, StyleProperty, VerticalAlign,
};
use samar_md::{Code, Token};

use super::Rgb;
use super::fonts;
use super::picture::Picture;
use super::tree::{BASE, Inline, Math, OBJECT, Shift, Style};

/// Vzdálenost účaří sousedních řádků jako násobek velikosti písma.
pub(super) const LEADING: f32 = 1.3;
/// Kód je proti okolnímu textu menší (DejaVu Sans Mono má vyšší malá písmena).
const CODE_SCALE: f32 = 9.0 / BASE;
/// Velikost horních a dolních indexů a jejich posun, v násobcích velikosti okolního písma.
const SHIFT_SCALE: f32 = 0.62;
const SUPER_RISE: f32 = 0.36;
const SUB_RISE: f32 = -0.14;
/// Volné místo nad obrázkem, stejné jako má řádek textu nad písmeny.
const IMAGE_GAP: f32 = 3.6;
/// Strana políčka úkolu.
pub(super) const TASK_SIDE: f32 = 0.75;

const MARK_FILL: Rgb = [0xff, 0xf2, 0xa8];
const CODE_FILL: Rgb = [242, 242, 242];
const DONE_FILL: Rgb = [90, 90, 90];

/// Prvek stránky; souřadnice v bodech od levého horního rohu, osa y dolů.
#[derive(Debug, Clone)]
pub(super) enum Item {
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        fill: Option<Rgb>,
        /// Tloušťka a barva obrysu.
        stroke: Option<(f32, Rgb)>,
    },
    Glyphs(Glyphs),
    /// Vzorec; `y` je účaří.
    Formula {
        x: f32,
        y: f32,
        scale: f32,
        math: Math,
    },
    Image {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        picture: usize,
    },
    /// Klikací plocha odkazu.
    Link {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        link: usize,
    },
}

/// Úsek glyfů jednoho písma a barvy; `y` je účaří.
#[derive(Debug, Clone)]
pub(super) struct Glyphs {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) size: f32,
    pub(super) color: Rgb,
    pub(super) font: FontData,
    pub(super) text: String,
    pub(super) glyphs: Vec<KrillaGlyph>,
}

impl Item {
    pub(super) fn shift(&mut self, dx: f32, dy: f32) {
        let (x, y) = match self {
            Self::Rect { x, y, .. }
            | Self::Formula { x, y, .. }
            | Self::Image { x, y, .. }
            | Self::Link { x, y, .. }
            | Self::Glyphs(Glyphs { x, y, .. }) => (x, y),
        };
        *x += dx;
        *y += dy;
    }
}

/// Čím je prvek řádku pro strukturu dokumentu.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Role {
    Text,
    Link(usize),
    /// Vzorec s popisem.
    Formula(String),
    /// Obrázek a odkaz, který je na něm.
    Image(usize, Option<usize>),
    /// Podklad, přeškrtnutí: čtečka ho přeskočí.
    Decoration,
}

/// Vysázený řádek; prvky jsou vůči jeho levému hornímu rohu.
#[derive(Debug)]
pub(super) struct Line {
    pub(super) height: f32,
    pub(super) baseline: f32,
    pub(super) items: Vec<(Item, Role)>,
}

/// Vzhled celého odstavce.
#[derive(Debug, Clone, Copy)]
pub(super) struct Look {
    pub(super) size: f32,
    pub(super) bold: bool,
    pub(super) align: Alignment,
}

impl Look {
    pub(super) fn plain(size: f32) -> Self {
        Self {
            size,
            bold: false,
            align: Alignment::Left,
        }
    }
}

/// Vzhled úseku textu, který `parley` přenese k jeho glyfům.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Ink {
    style: Style,
    /// Velikost písma okolí (ne indexu), podle ní se kreslí podklad.
    size: f32,
}

#[derive(Debug)]
enum Object {
    Math(Math, f32),
    Image { picture: usize, link: Option<usize> },
    Task(bool),
}

/// Odstavec rozlámaný do řádků.
pub(super) struct Text {
    layout: Layout<Ink>,
    source: String,
    objects: Vec<Object>,
}

/// Písma a pracovní paměť sazby, společné pro celý dokument.
pub(super) struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<Ink>,
}

impl Typesetter {
    pub(super) fn new() -> Self {
        Self {
            fonts: fonts::context(),
            layouts: LayoutContext::new(),
        }
    }

    /// Vysází obsah do šířky `width` (`None` = bez zalamování). Obrázky a vzorce širší než
    /// `limit` se zmenší.
    pub(super) fn text(
        &mut self,
        content: &[Inline],
        pictures: &[Picture],
        look: Look,
        width: Option<f32>,
        limit: f32,
    ) -> Text {
        let mut source = String::new();
        let mut spans: Vec<(Range<usize>, Style)> = Vec::new();
        let mut boxes: Vec<InlineBox> = Vec::new();
        let mut objects: Vec<Object> = Vec::new();
        for inline in content {
            let (object, w, ascent, descent) = match inline {
                Inline::Text(text, style) => {
                    let start = source.len();
                    source.push_str(text);
                    spans.push((start..source.len(), *style));
                    continue;
                }
                Inline::Break => {
                    source.push('\n');
                    continue;
                }
                Inline::Math(math) | Inline::Display(math) => {
                    let formula = &math.formula;
                    let scale = (look.size / BASE).min(limit / formula.width.max(0.1));
                    (
                        Object::Math(math.clone(), scale),
                        formula.width * scale,
                        formula.ascent * scale,
                        formula.descent * scale,
                    )
                }
                Inline::Image { picture, link } => {
                    let Some(shown) = pictures.get(*picture) else {
                        continue;
                    };
                    let scale = (limit / shown.width).min(1.0);
                    (
                        Object::Image {
                            picture: *picture,
                            link: *link,
                        },
                        shown.width * scale,
                        shown.height * scale + IMAGE_GAP,
                        0.0,
                    )
                }
                Inline::Task(done) => {
                    let side = TASK_SIDE * look.size;
                    (Object::Task(*done), side, side * 0.93, side * 0.07)
                }
            };
            boxes.push(InlineBox {
                id: objects.len() as u64,
                index: source.len(),
                width: w,
                height: ascent + descent,
                baseline: Some(ascent),
                vertical_align: VerticalAlign::BASELINE,
            });
            objects.push(object);
            source.push(OBJECT);
        }
        let line_height = LineHeight::Absolute(look.size * LEADING);
        let layout = self.layout(&source, look, line_height, width, false, |builder| {
            for (range, style) in &spans {
                let ink = Ink {
                    style: *style,
                    size: look.size,
                };
                builder.push(StyleProperty::Brush(ink), range.clone());
                if style.bold {
                    builder.push(StyleProperty::FontWeight(FontWeight::BOLD), range.clone());
                }
                if style.italic {
                    builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
                }
                let mut size = look.size;
                if style.code {
                    size *= CODE_SCALE;
                    builder.push(
                        StyleProperty::FontFamily(fonts::family(true)),
                        range.clone(),
                    );
                }
                let rise = match style.shift {
                    Shift::None => 0.0,
                    Shift::Super => SUPER_RISE,
                    Shift::Sub => SUB_RISE,
                };
                if style.shift != Shift::None {
                    size *= SHIFT_SCALE;
                    builder.push(
                        StyleProperty::VerticalAlign(VerticalAlign::length(rise * look.size)),
                        range.clone(),
                    );
                }
                if size < look.size {
                    builder.push(StyleProperty::FontSize(size), range.clone());
                    // Menší písmo nesmí řádek roztáhnout, výšku určuje okolní text.
                    builder.push(
                        StyleProperty::LineHeight(LineHeight::Absolute(0.0)),
                        range.clone(),
                    );
                }
            }
            boxes
                .into_iter()
                .for_each(|object| builder.push_inline_box(object));
        });
        Text {
            layout,
            source,
            objects,
        }
    }

    /// Vysází řádek kódu; úseky mají barvy podle zvýrazňovače.
    pub(super) fn code(
        &mut self,
        line: &str,
        tokens: &[(Range<usize>, Token)],
        size: f32,
        width: f32,
    ) -> Text {
        let look = Look::plain(size);
        let height = LineHeight::Absolute(size * CODE_LEADING);
        let layout = self.layout(line, look, height, Some(width), true, |builder| {
            for (range, token) in tokens {
                let ink = Ink {
                    style: Style {
                        color: token_color(*token),
                        ..Style::default()
                    },
                    size,
                };
                builder.push(StyleProperty::Brush(ink), range.clone());
            }
        });
        Text {
            layout,
            source: line.to_owned(),
            objects: Vec::new(),
        }
    }

    fn layout(
        &mut self,
        source: &str,
        look: Look,
        line_height: LineHeight,
        width: Option<f32>,
        mono: bool,
        style: impl FnOnce(&mut parley::RangedBuilder<'_, Ink>),
    ) -> Layout<Ink> {
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, source, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(fonts::family(mono)));
        builder.push_default(StyleProperty::FontSize(look.size));
        builder.push_default(StyleProperty::LineHeight(line_height));
        // Slovo delší než řádek (adresa) se rozdělí, jinak by vyčnívalo ze stránky.
        builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::BreakWord));
        builder.push_default(StyleProperty::Brush(Ink {
            style: Style::default(),
            size: look.size,
        }));
        if look.bold {
            builder.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
        }
        style(&mut builder);
        for word in long_words(source) {
            builder.push(StyleProperty::FontFeatures(PLAIN_FEATURES.into()), word);
        }
        let mut layout = builder.build(source);
        layout.set_alignment(look.align, AlignmentOptions::default());
        layout.break_all_lines(width);
        layout
    }
}

/// Od kolika bajtů se slovo sází bez vyrovnání párů a slitků. Zalomit takové slovo jde jen uprostřed
/// a `parley` by kvůli nim po každém řádku tvaroval znovu celý zbytek (300 kB base64 by trvalo
/// minuty).
const LONG_WORD: usize = 500;
const PLAIN_FEATURES: &str = r#""kern" 0, "liga" 0, "clig" 0, "calt" 0"#;

fn long_words(source: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    for word in source.split_inclusive(char::is_whitespace) {
        if word.len() > LONG_WORD {
            out.push(start..start + word.len());
        }
        start += word.len();
    }
    out
}

/// Vzdálenost řádků v bloku kódu.
pub(super) const CODE_LEADING: f32 = 1.4;

/// Rozdělí kód na řádky s barevnými úseky; tabulátor se rozepíše na mezery.
pub(super) fn code_lines(
    language: &str,
    source: &str,
) -> impl Iterator<Item = (String, Vec<(Range<usize>, Token)>)> {
    let mut state = Code::for_info(language);
    source.split('\n').map(move |line| {
        let line = expand_tabs(line);
        let tokens = match state.take() {
            Some(code) => {
                let (tokens, next) = code.line(&line);
                state = Some(next);
                tokens
            }
            None => Vec::new(),
        };
        (line, tokens)
    })
}

fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        match c {
            '\t' => {
                let count = 4 - column % 4;
                out.extend(std::iter::repeat_n(' ', count));
                column += count;
                continue;
            }
            OBJECT => out.push(char::REPLACEMENT_CHARACTER),
            c if c.is_control() => continue,
            c => out.push(c),
        }
        column += 1;
    }
    out
}

/// Barvy kódu na světlém podkladu.
fn token_color(token: Token) -> Option<Rgb> {
    Some(match token {
        Token::Keyword | Token::Operator => [0xd7, 0x3a, 0x49],
        Token::Function | Token::Type | Token::Property => [0x4b, 0x69, 0xc6],
        Token::Constant | Token::Number => [0xb6, 0x01, 0x57],
        Token::String => [0x19, 0x88, 0x10],
        Token::Comment => [0x74, 0x74, 0x7c],
        Token::Variable => return None,
    })
}

/// Políčko úkolu se spodním okrajem kousek pod účařím `y`.
pub(super) fn task_box(x: f32, y: f32, size: f32, done: bool) -> Item {
    let side = TASK_SIDE * size;
    Item::Rect {
        x,
        y: y - side * 0.93,
        width: side,
        height: side,
        radius: 0.0,
        fill: done.then_some(DONE_FILL),
        stroke: Some((0.6, [0, 0, 0])),
    }
}

impl Text {
    pub(super) fn len(&self) -> usize {
        self.layout.len()
    }

    pub(super) fn line_height(&self, index: usize) -> f32 {
        self.layout.get(index).map_or(0.0, |line| {
            let metrics = line.metrics();
            metrics.block_max_coord - metrics.block_min_coord
        })
    }

    /// Výška řádků od `from` do konce.
    pub(super) fn height_from(&self, from: usize) -> f32 {
        (from..self.len())
            .map(|index| self.line_height(index))
            .sum()
    }

    /// Šířka nejdelšího nedělitelného kusu a šířka bez zalamování.
    pub(super) fn content_widths(&self) -> (f32, f32) {
        let widths = self.layout.calculate_content_widths();
        (widths.min, widths.max)
    }

    pub(super) fn line(&self, index: usize) -> Option<Line> {
        let line = self.layout.get(index)?;
        let metrics = line.metrics();
        let top = metrics.block_min_coord;
        let mut ranges = glyph_ranges(&line).into_iter();
        let mut under: Vec<(Item, Role)> = Vec::new();
        let mut items: Vec<(Item, Role)> = Vec::new();
        for item in line.items() {
            match item {
                PositionedLayoutItem::GlyphRun(run) => {
                    let Ink { style, size } = run.style().brush;
                    let (x, width) = (run.offset(), run.advance());
                    let y = run.baseline() - top;
                    let font_size = run.run().font_size();
                    let glyphs: Vec<_> = run.glyphs().zip(ranges.by_ref()).collect();
                    let role = style.link.map_or(Role::Text, Role::Link);
                    if style.mark {
                        background(&mut under, x, width, y, size, MARK_FILL, 0.0);
                    }
                    if style.code {
                        background(&mut under, x - 1.2, width + 2.4, y, size, CODE_FILL, 2.0);
                    }
                    let start = glyphs.iter().map(|(_, range)| range.start).min();
                    let end = glyphs.iter().map(|(_, range)| range.end).max();
                    if let (Some(start), Some(end)) = (start, end) {
                        let glyphs = glyphs.into_iter().map(|(glyph, range)| {
                            KrillaGlyph::new(
                                GlyphId::new(glyph.id),
                                glyph.advance / font_size,
                                glyph.x / font_size,
                                -glyph.y / font_size,
                                0.0,
                                range.start - start..range.end - start,
                                None,
                            )
                        });
                        let glyphs = Glyphs {
                            x,
                            y,
                            size: font_size,
                            color: style.color.unwrap_or_default(),
                            font: run.run().font().clone(),
                            text: self.source.get(start..end).unwrap_or_default().to_owned(),
                            glyphs: glyphs.collect(),
                        };
                        items.push((Item::Glyphs(glyphs), role.clone()));
                    }
                    if style.strike {
                        let bar = Item::Rect {
                            x,
                            y: y - 0.26 * size,
                            width,
                            height: 0.05 * size,
                            radius: 0.0,
                            fill: Some(style.color.unwrap_or_default()),
                            stroke: None,
                        };
                        items.push((bar, Role::Decoration));
                    }
                    if let Some(link) = style.link {
                        let area = Item::Link {
                            x,
                            y: y - 0.8 * size,
                            width,
                            height: 1.05 * size,
                            link,
                        };
                        items.push((area, role));
                    }
                }
                PositionedLayoutItem::InlineBox(object) => {
                    let (x, y) = (object.x, object.y - top);
                    let index = usize::try_from(object.id).unwrap_or(usize::MAX);
                    match self.objects.get(index) {
                        Some(Object::Math(math, scale)) => {
                            let item = Item::Formula {
                                x,
                                y: y + object.baseline.unwrap_or(object.height),
                                scale: *scale,
                                math: math.clone(),
                            };
                            items.push((item, Role::Formula(math.latex.clone())));
                        }
                        Some(Object::Image { picture, link }) => {
                            let (y, height) = (y + IMAGE_GAP, object.height - IMAGE_GAP);
                            let width = object.width;
                            let role = Role::Image(*picture, *link);
                            let image = Item::Image {
                                x,
                                y,
                                width,
                                height,
                                picture: *picture,
                            };
                            items.push((image, role));
                            if let Some(link) = *link {
                                let area = Item::Link {
                                    x,
                                    y,
                                    width,
                                    height,
                                    link,
                                };
                                items.push((area, Role::Link(link)));
                            }
                        }
                        Some(Object::Task(done)) => {
                            let y = y + object.baseline.unwrap_or(object.height);
                            let item = task_box(x, y, object.width / TASK_SIDE, *done);
                            items.push((item, Role::Decoration));
                        }
                        None => {}
                    }
                }
            }
        }
        // Podklady první, jinak by zakryly konec předchozího úseku.
        under.append(&mut items);
        Some(Line {
            height: metrics.block_max_coord - top,
            baseline: metrics.baseline - top,
            items: under,
        })
    }
}

/// Podklad úseku textu; navazující podklad stejné barvy se jen prodlouží, ať není vidět spára.
fn background(
    under: &mut Vec<(Item, Role)>,
    x: f32,
    width: f32,
    baseline: f32,
    size: f32,
    color: Rgb,
    radius: f32,
) {
    if let Some((
        Item::Rect {
            x: last,
            width: length,
            fill: Some(fill),
            ..
        },
        _,
    )) = under.last_mut()
        && *fill == color
        && x <= *last + *length + 0.01
        && x > *last
    {
        *length = x + width - *last;
        return;
    }
    let rect = Item::Rect {
        x,
        y: baseline - 0.86 * size,
        width,
        height: 1.12 * size,
        radius,
        fill: Some(color),
        stroke: None,
    };
    under.push((rect, Role::Decoration));
}

/// Úsek zdrojového textu ke každému glyfu řádku ve stejném pořadí, v jakém glyfy vrací
/// [`parley::Line::items`]. Díky němu jde text v PDF hledat a kopírovat, i když má slitky.
fn glyph_ranges(line: &parley::Line<'_, Ink>) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for run in line.runs() {
        // Pokračování slitku nemá vlastní glyfy, jeho text patří k hlavnímu glyfu. V textu zprava
        // doleva stojí před ním, jinak za ním.
        let mut before: Option<Range<usize>> = None;
        let first = out.len();
        for cluster in run.visual_clusters() {
            let mut range = cluster.text_range();
            if cluster.is_ligature_continuation() {
                if run.is_rtl() {
                    before = Some(join(before, range));
                } else if let Some(last) = out[first..].last_mut() {
                    *last = join(Some(last.clone()), range);
                }
                continue;
            }
            if let Some(before) = before.take() {
                range = join(Some(before), range);
            }
            out.extend(cluster.glyphs().map(|_| range.clone()));
        }
    }
    out
}

fn join(a: Option<Range<usize>>, b: Range<usize>) -> Range<usize> {
    a.map_or(b.clone(), |a| a.start.min(b.start)..a.end.max(b.end))
}
