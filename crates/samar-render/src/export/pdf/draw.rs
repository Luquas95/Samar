//! Zápis rozvržených stránek do PDF přes `krilla`: glyfy, čáry, obrázky, odkazy, osnova a značky.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU16;
use std::sync::Arc;

use krilla::action::LinkAction;
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::error::KrillaError;
use krilla::geom::{Path, PathBuilder, Point, Rect, Size, Transform};
use krilla::graphic::Graphic;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ContentTag, Identifier, ListNumbering, SpanTag, TableHeaderScope, Tag, TagGroup,
    TagKind, TagTree,
};
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::{Document, SerializeSettings};
use resvg::tiny_skia::PathSegment;

use super::Rgb;
use super::flow::{Anchor, Kind, Node, PAGE_HEIGHT, PAGE_WIDTH, Pages, Placed};
use super::picture::{Art, Picture};
use super::text::{Glyphs, Item};
use super::tree::{Math, Note};
use crate::export::ExportError;
use crate::math::{GlyphAt, Shape};

/// Zapíše stránky do PDF.
pub(super) fn pdf(pages: &Pages, note: &Note, title: &str) -> Result<Vec<u8>, ExportError> {
    let failed = |error: KrillaError| ExportError(error.to_string());
    match write(pages, note, title, &HashSet::new()) {
        Err(KrillaError::Image(..) | KrillaError::SixteenBitImage(..)) => {
            // Poškozený obrázek se pozná až tady; místo něj zůstane prázdný rámeček.
            let broken = (0..note.pictures.len())
                .filter(|index| !note.pictures[*index].is_readable())
                .collect();
            write(pages, note, title, &broken).map_err(failed)
        }
        result => result.map_err(failed),
    }
}

fn write(
    pages: &Pages,
    note: &Note,
    title: &str,
    broken: &HashSet<usize>,
) -> Result<Vec<u8>, KrillaError> {
    let mut document = Document::new_with(SerializeSettings {
        enable_tagging: true,
        ..SerializeSettings::default()
    });
    document.set_metadata(
        Metadata::new()
            .title(title.to_owned())
            .language("cs".to_owned())
            .creator("Samar".to_owned()),
    );
    let mut painter = Painter {
        note,
        broken,
        fonts: HashMap::new(),
        graphics: HashMap::new(),
        tags: Tags::new(&pages.nodes),
    };
    for items in &pages.pages {
        let Some(settings) = PageSettings::from_wh(PAGE_WIDTH, PAGE_HEIGHT) else {
            continue;
        };
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        painter.page(&mut surface, items);
        surface.finish();
        for Placed { item, node } in items {
            let Item::Link {
                x,
                y,
                width,
                height,
                link,
            } = item
            else {
                continue;
            };
            let area = Rect::from_xywh(*x, *y, *width, *height);
            let (Some(area), Some(url)) = (area, note.links.get(*link)) else {
                continue;
            };
            let target = Target::Action(LinkAction::new(url.clone()).into());
            let annotation = Annotation::new_link(LinkAnnotation::new(area, target), None);
            match node {
                Some(node) => {
                    let id = page.add_tagged_annotation(annotation);
                    painter.tags.add(*node, id);
                }
                None => page.add_annotation(annotation),
            }
        }
        page.finish();
    }
    document.set_outline(outline(&pages.headings));
    document.set_tag_tree(painter.tags.tree());
    document.finish()
}

struct Painter<'a> {
    note: &'a Note,
    broken: &'a HashSet<usize>,
    /// Písma podle adresy jejich dat (všechna jsou přibalená, adresa se nemění).
    fonts: HashMap<usize, Option<Font>>,
    /// Hotové kresby podle indexu obrázku.
    graphics: HashMap<usize, Graphic>,
    tags: Tags<'a>,
}

impl Painter<'_> {
    fn page(&mut self, surface: &mut Surface<'_>, items: &[Placed]) {
        // Sousední prvky stejného uzlu sdílejí jednu značku obsahu.
        let mut open: Option<Option<usize>> = None;
        for Placed { item, node } in items {
            if matches!(item, Item::Link { .. }) {
                continue;
            }
            if open != Some(*node) {
                if open.is_some() {
                    surface.end_tagged();
                }
                let tag = match (node, item) {
                    (None, _) => ContentTag::Artifact(Artifact::default()),
                    (Some(_), Item::Glyphs(_)) => ContentTag::Span(SpanTag::empty()),
                    (Some(_), _) => ContentTag::Other,
                };
                let id = surface.start_tagged(tag);
                if let Some(node) = node {
                    self.tags.add(*node, id);
                }
                open = Some(*node);
            }
            self.item(surface, item);
        }
        if open.is_some() {
            surface.end_tagged();
        }
    }

    fn item(&mut self, surface: &mut Surface<'_>, item: &Item) {
        match item {
            Item::Rect {
                x,
                y,
                width,
                height,
                radius,
                fill,
                stroke,
            } => {
                surface.set_fill(fill.map(|color| solid(color, 1.0)));
                surface.set_stroke(stroke.map(|(width, color)| line(width, color, 1.0)));
                if (fill.is_some() || stroke.is_some())
                    && let Some(path) = rounded(*x, *y, *width, *height, *radius)
                {
                    surface.draw_path(&path);
                }
            }
            Item::Glyphs(Glyphs {
                x,
                y,
                size,
                color,
                font,
                text,
                glyphs,
            }) => {
                let key = font.data.data().as_ptr() as usize;
                let font = self.fonts.entry(key).or_insert_with(|| {
                    let (data, _) = font.data.clone().into_raw_parts();
                    Font::new(data.into(), font.index)
                });
                if let Some(font) = font {
                    surface.set_stroke(None);
                    surface.set_fill(Some(solid(*color, 1.0)));
                    let start = Point::from_xy(*x, *y);
                    surface.draw_glyphs(start, glyphs, font.clone(), text, *size, false);
                }
            }
            Item::Formula { x, y, scale, math } => self.formula(surface, *x, *y, *scale, math),
            Item::Image {
                x,
                y,
                width,
                height,
                picture: index,
            } => {
                let readable = !self.broken.contains(index);
                match self.note.pictures.get(*index).filter(|_| readable) {
                    Some(Picture {
                        art: Art::Vector(drawing),
                        ..
                    }) => {
                        // Stejný obrázek na víc místech se do PDF zapíše jednou.
                        let graphic = self
                            .graphics
                            .entry(*index)
                            .or_insert_with(|| drawing.graphic(surface));
                        let (w, h) = drawing.size;
                        surface.push_transform(&Transform::from_row(
                            *width / w,
                            0.0,
                            0.0,
                            *height / h,
                            *x,
                            *y,
                        ));
                        surface.draw_graphic(graphic.clone());
                        surface.pop();
                    }
                    Some(Picture {
                        art: Art::Raster(image),
                        turn,
                        ..
                    }) => {
                        // Fotka otočená o 90° má v souboru prohozenou šířku a výšku.
                        let (w, h) = if *turn >= 5 {
                            (*height, *width)
                        } else {
                            (*width, *height)
                        };
                        if let Some(size) = Size::from_wh(w, h) {
                            surface.push_transform(&Transform::from_translate(*x, *y));
                            surface.push_transform(&turned(*turn, *width, *height));
                            surface.draw_image(image.clone(), size);
                            surface.pop();
                            surface.pop();
                        }
                    }
                    None => {
                        surface.set_fill(None);
                        surface.set_stroke(Some(line(0.5, [160, 160, 160], 1.0)));
                        if let Some(path) = rounded(*x, *y, *width, *height, 0.0) {
                            surface.draw_path(&path);
                        }
                    }
                }
            }
            Item::Link { .. } => {}
        }
    }

    /// Vzorec: znaky jako text písma, čáry a velké závorky jako cesty.
    fn formula(&mut self, surface: &mut Surface<'_>, x: f32, y: f32, scale: f32, math: &Math) {
        let top = y - math.formula.ascent * scale;
        let point = |px: f32, py: f32| (x + px * scale, top + py * scale);
        for shape in &math.formula.shapes {
            let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
            let Shape { color, .. } = shape;
            let alpha = color.a;
            let color = [channel(color.r), channel(color.g), channel(color.b)];
            match (shape.stroke, shape.glyph) {
                (Some(width), _) => {
                    surface.set_fill(None);
                    surface.set_stroke(Some(line(width * scale, color, alpha)));
                }
                (None, glyph) => {
                    surface.set_stroke(None);
                    surface.set_fill(Some(solid(color, alpha)));
                    if let Some(glyph) = glyph
                        && self.math_glyph(surface, glyph, point(glyph.x, glyph.y), scale)
                    {
                        continue;
                    }
                }
            }
            if let Some(path) = converted(&shape.path, point) {
                surface.draw_path(&path);
            }
        }
    }

    /// Nakreslí znak vzorce písmem; `false`, když se písmo nedá vložit.
    fn math_glyph(
        &mut self,
        surface: &mut Surface<'_>,
        glyph: GlyphAt,
        (x, y): (f32, f32),
        scale: f32,
    ) -> bool {
        let font = self
            .fonts
            .entry(glyph.font.as_ptr() as usize)
            .or_insert_with(|| {
                let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(glyph.font);
                Font::new(data.into(), 0)
            });
        let Some(font) = font else {
            return false;
        };
        let text = glyph.ch.to_string();
        let id = GlyphId::new(glyph.id);
        let glyphs = [KrillaGlyph::new(
            id,
            0.0,
            0.0,
            0.0,
            0.0,
            0..text.len(),
            None,
        )];
        let start = Point::from_xy(x, y);
        surface.draw_glyphs(
            start,
            &glyphs,
            font.clone(),
            &text,
            glyph.size * scale,
            false,
        );
        true
    }
}

fn opacity(alpha: f32) -> NormalizedF32 {
    NormalizedF32::new(alpha.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE)
}

fn solid([r, g, b]: Rgb, alpha: f32) -> Fill {
    Fill {
        paint: rgb::Color::new(r, g, b).into(),
        opacity: opacity(alpha),
        ..Fill::default()
    }
}

fn line(width: f32, [r, g, b]: Rgb, alpha: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(r, g, b).into(),
        width,
        opacity: opacity(alpha),
        ..Stroke::default()
    }
}

/// Obdélník se zaoblenými rohy.
fn rounded(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Option<Path> {
    let mut path = PathBuilder::new();
    let radius = radius.min(width / 2.0).min(height / 2.0);
    if radius <= 0.0 {
        path.push_rect(Rect::from_xywh(x, y, width, height)?);
        return path.finish();
    }
    // Vzdálenost řídicích bodů, se kterou je Bézierova křivka skoro přesná čtvrtkružnice.
    let k = radius * 0.447_7;
    let (right, bottom) = (x + width, y + height);
    path.move_to(x + radius, y);
    path.line_to(right - radius, y);
    path.cubic_to(right - k, y, right, y + k, right, y + radius);
    path.line_to(right, bottom - radius);
    path.cubic_to(right, bottom - k, right - k, bottom, right - radius, bottom);
    path.line_to(x + radius, bottom);
    path.cubic_to(x + k, bottom, x, bottom - k, x, bottom - radius);
    path.line_to(x, y + radius);
    path.cubic_to(x, y + k, x + k, y, x + radius, y);
    path.close();
    path.finish()
}

/// Cesta pro PDF s body převedenými přes `point`.
pub(super) fn converted(
    path: &resvg::tiny_skia::Path,
    point: impl Fn(f32, f32) -> (f32, f32),
) -> Option<Path> {
    let mut out = PathBuilder::new();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                let (x, y) = point(p.x, p.y);
                out.move_to(x, y);
            }
            PathSegment::LineTo(p) => {
                let (x, y) = point(p.x, p.y);
                out.line_to(x, y);
            }
            PathSegment::QuadTo(a, p) => {
                let ((ax, ay), (x, y)) = (point(a.x, a.y), point(p.x, p.y));
                out.quad_to(ax, ay, x, y);
            }
            PathSegment::CubicTo(a, b, p) => {
                let ((ax, ay), (bx, by), (x, y)) =
                    (point(a.x, a.y), point(b.x, b.y), point(p.x, p.y));
                out.cubic_to(ax, ay, bx, by, x, y);
            }
            PathSegment::Close => out.close(),
        }
    }
    out.finish()
}

/// Převod obrázku ze souboru do rámečku `width` × `height` podle otočení z EXIF.
fn turned(turn: u8, width: f32, height: f32) -> Transform {
    match turn {
        2 => Transform::from_row(-1.0, 0.0, 0.0, 1.0, width, 0.0),
        3 => Transform::from_row(-1.0, 0.0, 0.0, -1.0, width, height),
        4 => Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, height),
        5 => Transform::from_row(0.0, 1.0, 1.0, 0.0, 0.0, 0.0),
        6 => Transform::from_row(0.0, 1.0, -1.0, 0.0, width, 0.0),
        7 => Transform::from_row(0.0, -1.0, -1.0, 0.0, width, height),
        8 => Transform::from_row(0.0, -1.0, 1.0, 0.0, 0.0, height),
        _ => Transform::identity(),
    }
}

/// Osnova (záložky) z nadpisů, vnořená podle úrovní.
fn outline(headings: &[Anchor]) -> Outline {
    let mut outline = Outline::new();
    // Otevřené nadpisy od nejvyšší úrovně; hotový se připojí k tomu nad sebou.
    let mut open: Vec<(u8, OutlineNode)> = Vec::new();
    let close = |open: &mut Vec<(u8, OutlineNode)>, outline: &mut Outline, level: u8| {
        while open.last().is_some_and(|(last, _)| *last >= level) {
            let Some((_, node)) = open.pop() else { break };
            match open.last_mut() {
                Some((_, parent)) => parent.push_child(node),
                None => outline.push_child(node),
            }
        }
    };
    for heading in headings.iter().filter(|heading| !heading.text.is_empty()) {
        close(&mut open, &mut outline, heading.level);
        let target = XyzDestination::new(heading.page, Point::from_xy(0.0, heading.y));
        open.push((
            heading.level,
            OutlineNode::new(heading.text.clone(), target),
        ));
    }
    close(&mut open, &mut outline, 0);
    outline
}

enum Child {
    Node(usize),
    Content(Identifier),
}

/// Strom značek. Uzel se k rodiči připojí s prvním obsahem, takže pořadí odpovídá čtení a uzly
/// bez obsahu se nezapíšou.
struct Tags<'a> {
    nodes: &'a [Node],
    children: Vec<Vec<Child>>,
    attached: Vec<bool>,
    root: Vec<usize>,
}

impl<'a> Tags<'a> {
    fn new(nodes: &'a [Node]) -> Self {
        Self {
            nodes,
            children: nodes.iter().map(|_| Vec::new()).collect(),
            attached: vec![false; nodes.len()],
            root: Vec::new(),
        }
    }

    fn add(&mut self, node: usize, id: Identifier) {
        self.children[node].push(Child::Content(id));
        let mut node = node;
        while !self.attached[node] {
            self.attached[node] = true;
            match self.nodes[node].parent {
                Some(parent) => {
                    self.children[parent].push(Child::Node(node));
                    node = parent;
                }
                None => self.root.push(node),
            }
        }
    }

    fn tree(mut self) -> TagTree {
        let mut tree = TagTree::new().with_lang(Some("cs".to_owned()));
        for node in std::mem::take(&mut self.root) {
            let group = self.group(node);
            tree.push(group);
        }
        tree
    }

    /// Hloubku rekurze omezuje hloubka vnoření bloků.
    fn group(&mut self, node: usize) -> TagGroup {
        let mut group = TagGroup::new(tag(&self.nodes[node].kind));
        for child in std::mem::take(&mut self.children[node]) {
            match child {
                Child::Content(id) => group.push(id),
                Child::Node(node) => group.push(self.group(node)),
            }
        }
        group
    }
}

fn tag(kind: &Kind) -> TagKind {
    match kind {
        Kind::Paragraph => Tag::P.into(),
        Kind::Heading(level, title) => {
            let level = NonZeroU16::new(u16::from(*level)).unwrap_or(NonZeroU16::MIN);
            Tag::Hn(level, Some(title.clone())).into()
        }
        Kind::Quote => Tag::BlockQuote.into(),
        Kind::List(true) => Tag::L(ListNumbering::Decimal).into(),
        Kind::List(false) => Tag::L(ListNumbering::Disc).into(),
        Kind::ListItem => Tag::LI.into(),
        Kind::Label => Tag::Lbl.into(),
        Kind::ListBody => Tag::LBody.into(),
        Kind::Code => Tag::Code.into(),
        Kind::Table => Tag::Table.into(),
        Kind::Row => Tag::TR.into(),
        Kind::HeadCell => Tag::TH(TableHeaderScope::Column).into(),
        Kind::Cell => Tag::TD.into(),
        Kind::Link => Tag::Link.into(),
        Kind::Figure(alt) => Tag::Figure(Some(alt.clone())).into(),
        Kind::Formula(latex) => Tag::Formula(Some(latex.clone())).into(),
        Kind::Note => Tag::Note.into(),
    }
}
