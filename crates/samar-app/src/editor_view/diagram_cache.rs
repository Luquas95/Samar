//! Kreslení diagramů mermaid nativně přes Iced canvas (ADR 0034): `samar_render::mermaid` dá
//! scénu (obdélníky, křivky, text…), tady se z ní skládá geometrie. Scéna (rozvržení, drahá
//! část) se drží v cache. Geometrie se skládá při každém kreslení: geometrie z `canvas::Cache`
//! zůstávala po rolování kreslená na staré pozici (#130). Každý diagram má vlastní vrstvu.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::text::Alignment;
use iced::widget::canvas::{self, Fill, Frame, LineCap, LineDash, LineJoin, Path, Stroke};
use iced::{Color, Pixels, Point, Rectangle, Size, Vector, alignment};
use samar_render::mermaid::{self, Anchor, PathCmd, Prim, Scene, Style, Theme};

use super::syntax::diagram_theme;
use super::widget::Colors;

/// Nejvíc diagramů v cache; při přetečení se vyprázdní.
const LIMIT: usize = 64;

type Key = (String, u32, Vec<u8>);

thread_local! {
    static CACHE: RefCell<HashMap<Key, Option<Arc<Scene>>>> = RefCell::new(HashMap::new());
}

fn rgb(color: Color) -> [u8; 3] {
    let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

/// Téma diagramu z barev editoru: čáry a text v barvě textu, popisky tlumeně, zvýraznění barvou
/// úkolů a pozadí pod popisky hran jako pozadí editoru.
pub(crate) fn theme_of(colors: &Colors, font: f32) -> Theme {
    let text = rgb(colors.text);
    let background = rgb(colors.background);
    Theme {
        text,
        muted: rgb(colors.muted),
        line: text,
        node_fill: background,
        node_stroke: text,
        accent: rgb(colors.task),
        cluster_stroke: rgb(colors.muted),
        background,
        ..diagram_theme(font)
    }
}

fn color(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

fn font(bold: bool) -> iced::Font {
    iced::Font {
        weight: if bold {
            iced::font::Weight::Bold
        } else {
            iced::font::Weight::Normal
        },
        ..iced::Font::with_name("Liberation Sans")
    }
}

/// Cesta z příkazů scény; `to` převede bod scény do souřadnic geometrie.
fn path_of(cmds: &[PathCmd], to: &impl Fn(f32, f32) -> Point) -> Path {
    Path::new(|b| {
        for cmd in cmds {
            match *cmd {
                PathCmd::Move(p) => b.move_to(to(p.x, p.y)),
                PathCmd::Line(p) => b.line_to(to(p.x, p.y)),
                PathCmd::Cubic(a, c, e) => {
                    b.bezier_curve_to(to(a.x, a.y), to(c.x, c.y), to(e.x, e.y));
                }
                PathCmd::Close => b.close(),
            }
        }
    })
}

/// Vyplní a obtáhne tvar podle stylu.
fn paint(frame: &mut Frame<iced::Renderer>, path: &Path, style: &Style, k: f32) {
    if let Some(fill) = style.fill {
        frame.fill(path, Fill::from(color(fill)));
    }
    if let Some(stroke) = style.stroke {
        let dash: Vec<f32> = style
            .dash
            .as_deref()
            .map(|d| {
                d.split_whitespace()
                    .filter_map(|t| t.trim_end_matches("px").parse::<f32>().ok())
                    .map(|v| v * k)
                    .collect()
            })
            .unwrap_or_default();
        let mut line = Stroke::default()
            .with_color(color(stroke))
            .with_width((style.width * k).max(0.5))
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        if !dash.is_empty() {
            line.line_dash = LineDash {
                segments: &dash,
                offset: 0,
            };
        }
        frame.stroke(path, line);
    }
}

/// Složí scénu do geometrie o měřítku `k` (body scény × `k`): s `text` jen popisky, jinak jen
/// tvary. Popisky jdou do vlastní vrstvy nad tvary, jinak je zakryla výplň uzlů.
fn draw_scene(frame: &mut Frame<iced::Renderer>, scene: &Scene, k: f32, text: bool) {
    let to = |x: f32, y: f32| Point::new((x + scene.dx) * k, (y + scene.dy) * k);
    for prim in &scene.prims {
        if matches!(prim, Prim::Text { .. }) != text {
            continue;
        }
        match prim {
            Prim::Rect {
                x,
                y,
                w,
                h,
                radius,
                style,
            } => {
                let path = Path::new(|b| {
                    b.rounded_rectangle(
                        to(*x, *y),
                        Size::new(w * k, h * k),
                        iced::border::Radius::from(radius * k),
                    );
                });
                paint(frame, &path, style, k);
            }
            Prim::Ellipse {
                cx,
                cy,
                rx,
                ry,
                style,
            } => {
                let path = Path::new(|b| {
                    b.ellipse(canvas::path::arc::Elliptical {
                        center: to(*cx, *cy),
                        radii: Vector::new(rx * k, ry * k),
                        rotation: iced::Radians(0.0),
                        start_angle: iced::Radians(0.0),
                        end_angle: iced::Radians(std::f32::consts::TAU),
                    });
                    b.close();
                });
                paint(frame, &path, style, k);
            }
            Prim::Polygon { points, style } => {
                let path = Path::new(|b| {
                    for (i, p) in points.iter().enumerate() {
                        if i == 0 {
                            b.move_to(to(p.x, p.y));
                        } else {
                            b.line_to(to(p.x, p.y));
                        }
                    }
                    b.close();
                });
                paint(frame, &path, style, k);
            }
            Prim::Path { cmds, style } => paint(frame, &path_of(cmds, &to), style, k),
            Prim::Line { a, b, style } => {
                let path = Path::line(to(a.x, a.y), to(b.x, b.y));
                paint(frame, &path, style, k);
            }
            Prim::Text {
                x,
                y,
                lines,
                size,
                color: ink,
                anchor,
                bold,
            } => {
                let lh = size * mermaid::LINE_FACTOR;
                let top = y - (lines.len() as f32 - 1.0) * lh / 2.0;
                for (i, line) in lines.iter().enumerate() {
                    frame.fill_text(canvas::Text {
                        content: line.clone(),
                        position: to(*x, top + i as f32 * lh),
                        color: color(*ink),
                        size: Pixels(size * k),
                        font: font(*bold),
                        align_x: match anchor {
                            Anchor::Start => Alignment::Left,
                            Anchor::Middle => Alignment::Center,
                        },
                        align_y: alignment::Vertical::Center,
                        ..canvas::Text::default()
                    });
                }
            }
        }
    }
}

/// Nakreslí diagram do obdélníku `rect` (už posunutého do souřadnic vrstvy), oříznutý na `clip`
/// (viditelná část editoru). `false`, když se diagram nedá vykreslit; volající pak ukáže zdroj.
pub(super) fn draw_diagram(
    renderer: &mut iced::Renderer,
    source: &str,
    size: f32,
    rect: Rectangle,
    clip: Rectangle,
    colors: &Colors,
) -> bool {
    draw_scaled(renderer, source, size, rect, clip, colors, false)
}

/// Scéna diagramu z cache (rozvržení je drahé, počítá se jednou pro text, písmo a barvy).
fn cached_scene(source: &str, size: f32, colors: &Colors) -> Option<Arc<Scene>> {
    let theme = theme_of(colors, size);
    let mut palette: Vec<u8> = [theme.text, theme.muted, theme.accent, theme.background]
        .into_iter()
        .flatten()
        .collect();
    palette.extend(theme.palette.iter().flatten());
    let key = (source.to_owned(), size.to_bits(), palette);
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= LIMIT && !cache.contains_key(&key) {
            cache.clear();
        }
        cache
            .entry(key)
            .or_insert_with(|| {
                mermaid::render_svg(source, &theme)
                    .ok()
                    .map(|d| Arc::new(d.scene))
            })
            .clone()
    })
}

/// Nakreslí diagram do `rect`: na šířku, nebo (`fit`) celý dovnitř obdélníku, vycentrovaný.
fn draw_scaled(
    renderer: &mut iced::Renderer,
    source: &str,
    size: f32,
    rect: Rectangle,
    clip: Rectangle,
    colors: &Colors,
    fit: bool,
) -> bool {
    let Some(scene) = cached_scene(source, size, colors) else {
        return false;
    };
    let mut rect = rect;
    let mut k = rect.width / scene.width.max(1.0);
    if fit {
        k = k.min(rect.height / scene.height.max(1.0)).min(1.0);
        let (w, h) = (scene.width * k, scene.height * k);
        rect = Rectangle {
            x: rect.x + (rect.width - w) / 2.0,
            y: rect.y + (rect.height - h) / 2.0,
            width: w,
            height: h,
        };
    }
    let Some(clip) = rect.intersection(&clip) else {
        return true;
    };
    // Tvary i popisky každého diagramu ve vlastních vrstvách: se dvěma diagramy v jedné vrstvě
    // přišel první o tvary (iced_wgpu) a popisky musí ležet nad výplní uzlů.
    for text in [false, true] {
        let mut frame = Frame::new(renderer, rect.size());
        draw_scene(&mut frame, &scene, k, text);
        let geometry = frame.into_geometry();
        renderer.with_layer(clip, |renderer| {
            renderer.with_translation(Vector::new(rect.x, rect.y), |renderer| {
                renderer.draw_geometry(geometry);
            });
        });
    }
    true
}

/// Diagram mermaid jako samostatný prvek (widget Blok na ploše Domů): vejde se celý do místa,
/// které dostane. Nejde-li vykreslit, ukáže zdroj.
pub(crate) struct Diagram {
    pub source: String,
    pub size: f32,
    pub colors: Colors,
}

impl<Message> iced::advanced::Widget<Message, iced::Theme, iced::Renderer> for Diagram {
    fn size(&self) -> Size<iced::Length> {
        Size::new(iced::Length::Fill, iced::Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut iced::advanced::widget::Tree,
        _renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        iced::advanced::layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        _cursor: iced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        if !draw_scaled(
            renderer,
            &self.source,
            self.size,
            bounds,
            clip,
            &self.colors,
            true,
        ) {
            iced::advanced::text::Renderer::fill_text(
                renderer,
                iced::advanced::Text {
                    content: self.source.clone(),
                    bounds: bounds.size(),
                    size: Pixels(self.size),
                    line_height: iced::advanced::text::LineHeight::default(),
                    font: iced::Font::MONOSPACE,
                    align_x: Alignment::Left,
                    align_y: alignment::Vertical::Top,
                    shaping: iced::advanced::text::Shaping::Advanced,
                    wrapping: iced::advanced::text::Wrapping::Word,
                },
                bounds.position(),
                self.colors.muted,
                clip,
            );
        }
    }
}

impl<'a, Message: 'a> From<Diagram> for iced::Element<'a, Message> {
    fn from(diagram: Diagram) -> Self {
        iced::Element::new(diagram)
    }
}
