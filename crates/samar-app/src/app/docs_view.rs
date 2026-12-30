//! Zobrazení dokumentů (ADR 0037): kreslení scény přes Iced `canvas` s výběrem, přesunem,
//! kreslením tvarů a tužkou, a čtečka PDF a EPUB s panelem anotací.

use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke, Text};
use iced::widget::{
    Id, Space, button, column, container, image, row, scrollable, text, text_input,
};
use iced::{Color, Element, Length, Point, Rectangle, Size, Vector, mouse};
use samar_canvas::{Align, Geometry, Shape, Tool};
use samar_core::DocumentKind;
use samar_reader::{BlockKind, Location};

use super::docs::{Content, DocMessage, DrawingState, EditTarget, EpubState, Notes, PdfState};
use super::graph::Camera;
use super::palette::OverlayKind;
use super::{Message, Samar};
use crate::style;

/// Dva kliknutí do této doby a vzdálenosti jsou dvojklik.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Vzdálenost čtverečku pro změnu velikosti od rohu (v bodech obrazovky).
const HANDLE: f32 = 9.0;

pub(crate) fn edit_id() -> Id {
    Id::new("doc-edit")
}

/// Barvy kresby z tématu.
#[derive(Debug, Clone, Copy)]
struct Palette {
    text: Color,
    accent: Color,
    line: Color,
}

fn rgba(color: [u8; 4], opacity: f32) -> Color {
    Color::from_rgba8(
        color[0],
        color[1],
        color[2],
        color[3] as f32 / 255.0 * opacity,
    )
}

/// Stav myši uvnitř plátna (nepatří do modelu).
#[derive(Debug, Default)]
pub(crate) struct Interaction {
    /// Poslední bod tažení pozadí.
    pan: Option<Point>,
    /// Tažený prvek a jeho poslední poloha ve světě.
    drag: Option<(String, [f32; 2])>,
    /// Prvek, kterému se mění velikost.
    resize: Option<String>,
    /// Body tvaru, který se právě kreslí (ve světě).
    shape: Option<Vec<[f32; 2]>>,
    last_click: Option<(Instant, Point)>,
}

/// Plátno kresby.
struct DocCanvas<'a> {
    state: &'a DrawingState,
    palette: Palette,
    editing: bool,
}

impl DocCanvas<'_> {
    fn camera(&self, size: Size) -> Camera {
        self.state.camera_for(size)
    }

    fn resizable(shape: &Shape) -> bool {
        matches!(
            shape.geometry,
            Geometry::Rect { .. } | Geometry::Ellipse { .. } | Geometry::Diamond { .. }
        )
    }

    /// Je bod `at` (obrazovka) na čtverečku změny velikosti vybraného prvku?
    fn on_handle(&self, at: Point, size: Size) -> Option<&Shape> {
        let shape = self
            .state
            .selected
            .as_deref()
            .and_then(|id| self.state.scene.find(id))
            .filter(|s| Self::resizable(s))?;
        let b = shape.bounds();
        let corner = self.camera(size).to_screen([b[2], b[3]], size);
        ((at.x - corner.x).abs() <= HANDLE && (at.y - corner.y).abs() <= HANDLE).then_some(shape)
    }

    fn paint(&self, frame: &mut Frame, size: Size) {
        let scene = &self.state.scene;
        let camera = self.camera(size);
        if let Some(background) = scene.background {
            frame.fill_rectangle(Point::ORIGIN, size, rgba(background, 1.0));
        }
        let default_stroke = if scene.background.is_some() {
            Color::BLACK
        } else {
            self.palette.text
        };
        for shape in &scene.shapes {
            paint_shape(frame, shape, camera, size, default_stroke, self.palette);
        }
        if let Some(shape) = self.state.selected.as_deref().and_then(|id| scene.find(id)) {
            let b = shape.bounds();
            let (a, c) = (
                camera.to_screen([b[0], b[1]], size),
                camera.to_screen([b[2], b[3]], size),
            );
            let outline = Path::rectangle(
                Point::new(a.x - 4.0, a.y - 4.0),
                Size::new(c.x - a.x + 8.0, c.y - a.y + 8.0),
            );
            let mut stroke = Stroke::default()
                .with_width(1.5)
                .with_color(self.palette.accent);
            stroke.line_dash = LineDash {
                segments: &[5.0, 4.0],
                offset: 0,
            };
            frame.stroke(&outline, stroke);
            if Self::resizable(shape) {
                frame.fill_rectangle(
                    Point::new(c.x - 4.0, c.y - 4.0),
                    Size::new(8.0, 8.0),
                    self.palette.accent,
                );
            }
        }
    }

    /// Tvar, který se právě kreslí tažením.
    fn paint_preview(&self, frame: &mut Frame, size: Size, points: &[[f32; 2]]) {
        let camera = self.camera(size);
        let tool = self.state.tool;
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return;
        };
        let (a, c) = (
            camera.to_screen(*first, size),
            camera.to_screen(*last, size),
        );
        let stroke = Stroke::default()
            .with_width(1.5)
            .with_color(self.palette.accent);
        let rect = |frame: &mut Frame| {
            frame.stroke(
                &Path::rectangle(
                    Point::new(a.x.min(c.x), a.y.min(c.y)),
                    Size::new((c.x - a.x).abs(), (c.y - a.y).abs()),
                ),
                stroke,
            );
        };
        match tool {
            Tool::Rect | Tool::Group | Tool::Diamond | Tool::Ellipse => rect(frame),
            Tool::Line | Tool::Arrow => frame.stroke(&Path::line(a, c), stroke),
            Tool::Draw => {
                let path = Path::new(|b| {
                    for (i, p) in points.iter().enumerate() {
                        let at = camera.to_screen(*p, size);
                        if i == 0 {
                            b.move_to(at);
                        } else {
                            b.line_to(at);
                        }
                    }
                });
                frame.stroke(&path, stroke);
            }
            Tool::Select | Tool::Text => {}
        }
    }
}

fn path_of(shape: &Shape, camera: Camera, size: Size) -> Option<Path> {
    let to = |p: [f32; 2]| camera.to_screen(p, size);
    Some(match &shape.geometry {
        Geometry::Rect { x, y, w, h, radius } => {
            let (a, c) = (to([*x, *y]), to([x + w, y + h]));
            let top_left = Point::new(a.x.min(c.x), a.y.min(c.y));
            let extent = Size::new((c.x - a.x).abs(), (c.y - a.y).abs());
            if *radius > 0.0 {
                Path::rounded_rectangle(top_left, extent, (radius * camera.zoom).into())
            } else {
                Path::rectangle(top_left, extent)
            }
        }
        Geometry::Ellipse { x, y, w, h } => {
            let (a, c) = (to([*x, *y]), to([x + w, y + h]));
            let center = Point::new((a.x + c.x) / 2.0, (a.y + c.y) / 2.0);
            let radii = Vector::new((c.x - a.x).abs() / 2.0, (c.y - a.y).abs() / 2.0);
            Path::new(|b| {
                b.ellipse(canvas::path::arc::Elliptical {
                    center,
                    radii,
                    rotation: iced::Radians(0.0),
                    start_angle: iced::Radians(0.0),
                    end_angle: iced::Radians(std::f32::consts::TAU),
                });
            })
        }
        Geometry::Diamond { x, y, w, h } => {
            let (a, c) = (to([*x, *y]), to([x + w, y + h]));
            let (mx, my) = ((a.x + c.x) / 2.0, (a.y + c.y) / 2.0);
            Path::new(|b| {
                b.move_to(Point::new(mx, a.y));
                b.line_to(Point::new(c.x, my));
                b.line_to(Point::new(mx, c.y));
                b.line_to(Point::new(a.x, my));
                b.close();
            })
        }
        Geometry::Path {
            points,
            closed,
            smooth,
        } => {
            if points.len() < 2 {
                return None;
            }
            let screen: Vec<Point> = points.iter().map(|p| to(*p)).collect();
            Path::new(|b| {
                b.move_to(screen[0]);
                if *smooth && screen.len() > 2 {
                    for pair in screen.windows(2) {
                        let mid = Point::new(
                            (pair[0].x + pair[1].x) / 2.0,
                            (pair[0].y + pair[1].y) / 2.0,
                        );
                        b.quadratic_curve_to(pair[0], mid);
                    }
                    if let Some(last) = screen.last() {
                        b.line_to(*last);
                    }
                } else {
                    for p in &screen[1..] {
                        b.line_to(*p);
                    }
                }
                if *closed {
                    b.close();
                }
            })
        }
        Geometry::Text { .. } => return None,
    })
}

fn paint_shape(
    frame: &mut Frame,
    shape: &Shape,
    camera: Camera,
    size: Size,
    default_stroke: Color,
    palette: Palette,
) {
    let b = shape.bounds();
    let (a, c) = (
        camera.to_screen([b[0], b[1]], size),
        camera.to_screen([b[2], b[3]], size),
    );
    // Co je celé mimo plátno, se nekreslí.
    if c.x < 0.0 || c.y < 0.0 || a.x > size.width || a.y > size.height {
        return;
    }
    let center = Point::new((a.x + c.x) / 2.0, (a.y + c.y) / 2.0);
    let draw = |frame: &mut Frame| {
        let stroke_color = shape
            .stroke
            .map_or(default_stroke, |s| rgba(s, shape.opacity));
        if let Geometry::Text {
            x,
            y,
            w,
            text,
            size: font,
            align,
        } = &shape.geometry
        {
            let pixels = font * camera.zoom;
            if pixels < 3.0 {
                return;
            }
            let origin = camera.to_screen([*x, *y], size);
            let (position, align_x) = match align {
                Align::Left => (origin, iced::alignment::Horizontal::Left),
                Align::Center => (
                    Point::new(origin.x + w * camera.zoom / 2.0, origin.y),
                    iced::alignment::Horizontal::Center,
                ),
                Align::Right => (
                    Point::new(origin.x + w * camera.zoom, origin.y),
                    iced::alignment::Horizontal::Right,
                ),
            };
            let color = if shape.stroke.is_some() {
                stroke_color
            } else {
                palette.text
            };
            // Nadpis v kartě plátna je tučný (UX-36); výška řádku odpovídá sazbě scény.
            let font = if shape.bold {
                iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..iced::Font::DEFAULT
                }
            } else {
                iced::Font::DEFAULT
            };
            frame.fill_text(Text {
                content: text.clone(),
                position,
                color,
                size: pixels.into(),
                line_height: text::LineHeight::Relative(1.25),
                font,
                align_x: align_x.into(),
                ..Text::default()
            });
            return;
        }
        let Some(path) = path_of(shape, camera, size) else {
            return;
        };
        if let Some(fill) = shape.fill {
            frame.fill(&path, rgba(fill, shape.opacity));
        }
        if shape.stroke.is_some() || shape.fill.is_none() {
            let mut stroke = Stroke::default()
                .with_width((shape.width * camera.zoom).max(1.0))
                .with_color(if shape.stroke.is_some() {
                    stroke_color
                } else {
                    palette.line
                })
                .with_line_cap(canvas::LineCap::Round)
                .with_line_join(canvas::LineJoin::Round);
            if shape.dashed {
                stroke.line_dash = LineDash {
                    segments: &[8.0, 6.0],
                    offset: 0,
                };
            }
            frame.stroke(&path, stroke);
            if let Geometry::Path { points, .. } = &shape.geometry {
                if shape.arrow_end && points.len() >= 2 {
                    arrow_head(
                        frame,
                        camera.to_screen(points[points.len() - 2], size),
                        camera.to_screen(points[points.len() - 1], size),
                        stroke_color,
                        camera.zoom,
                    );
                }
                if shape.arrow_start && points.len() >= 2 {
                    arrow_head(
                        frame,
                        camera.to_screen(points[1], size),
                        camera.to_screen(points[0], size),
                        stroke_color,
                        camera.zoom,
                    );
                }
            }
        }
    };
    if shape.angle == 0.0 {
        draw(frame);
    } else {
        frame.with_save(|frame| {
            frame.translate(Vector::new(center.x, center.y));
            frame.rotate(shape.angle);
            frame.translate(Vector::new(-center.x, -center.y));
            draw(frame);
        });
    }
}

/// Hrot šipky na konci úsečky `from` → `tip`.
fn arrow_head(frame: &mut Frame, from: Point, tip: Point, color: Color, zoom: f32) {
    let (dx, dy) = (tip.x - from.x, tip.y - from.y);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1.0 {
        return;
    }
    let (ux, uy) = (dx / length, dy / length);
    let size = (12.0 * zoom.sqrt()).clamp(7.0, 22.0);
    let spread = 0.45_f32;
    let wing = |sign: f32| {
        let (sin, cos) = (sign * spread).sin_cos();
        Point::new(
            tip.x - size * (ux * cos - uy * sin),
            tip.y - size * (ux * sin + uy * cos),
        )
    };
    let path = Path::new(|b| {
        b.move_to(wing(1.0));
        b.line_to(tip);
        b.line_to(wing(-1.0));
    });
    frame.stroke(
        &path,
        Stroke::default()
            .with_width(1.8)
            .with_color(color)
            .with_line_cap(canvas::LineCap::Round),
    );
}

impl canvas::Program<Message> for DocCanvas<'_> {
    type State = Interaction;

    fn update(
        &self,
        interaction: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let size = bounds.size();
        let publish = |m: DocMessage| Some(canvas::Action::publish(Message::Doc(m)).and_capture());
        let camera = self.camera(size);
        let relative = |position: Point| Point::new(position.x - bounds.x, position.y - bounds.y);
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let at = cursor.position_in(bounds)?;
                let world = camera.to_world(at, size);
                if matches!(button, mouse::Button::Middle | mouse::Button::Right) {
                    interaction.pan = Some(at);
                    return Some(canvas::Action::capture());
                }
                if *button != mouse::Button::Left {
                    return None;
                }
                match self.state.tool {
                    Tool::Select => {
                        if let Some(shape) = self.on_handle(at, size) {
                            interaction.resize = Some(shape.id.clone());
                            return publish(DocMessage::Select(Some(shape.id.clone())));
                        }
                        let hit = self
                            .state
                            .scene
                            .hit(world, 6.0 / camera.zoom)
                            .map(|s| s.id.clone());
                        let now = Instant::now();
                        let double = interaction.last_click.is_some_and(|(at_time, point)| {
                            now.duration_since(at_time) <= DOUBLE_CLICK
                                && (point.x - at.x).abs() < 6.0
                                && (point.y - at.y).abs() < 6.0
                        });
                        interaction.last_click = Some((now, at));
                        match hit {
                            Some(id) if double => {
                                interaction.last_click = None;
                                publish(DocMessage::EditText(id))
                            }
                            Some(id) => {
                                interaction.drag = Some((id.clone(), world));
                                publish(DocMessage::Select(Some(id)))
                            }
                            None => {
                                interaction.pan = Some(at);
                                publish(DocMessage::Select(None))
                            }
                        }
                    }
                    Tool::Text => publish(DocMessage::NewText(world)),
                    _ => {
                        interaction.shape = Some(vec![world]);
                        Some(canvas::Action::capture())
                    }
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = relative(cursor.position()?);
                let world = camera.to_world(at, size);
                if let Some(id) = &interaction.resize {
                    let shape = self.state.scene.find(id)?;
                    let b = shape.bounds();
                    return publish(DocMessage::Resize {
                        id: id.clone(),
                        size: [world[0] - b[0], world[1] - b[1]],
                    });
                }
                if let Some((id, last)) = &mut interaction.drag {
                    let delta = [world[0] - last[0], world[1] - last[1]];
                    *last = world;
                    return publish(DocMessage::Move {
                        id: id.clone(),
                        delta,
                    });
                }
                if let Some(last) = interaction.pan {
                    interaction.pan = Some(at);
                    return publish(DocMessage::Pan {
                        delta: Vector::new(at.x - last.x, at.y - last.y),
                        size,
                    });
                }
                if let Some(points) = &mut interaction.shape {
                    if self.state.tool == Tool::Draw {
                        points.push(world);
                    } else {
                        points.truncate(1);
                        points.push(world);
                    }
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(button)) => {
                if matches!(button, mouse::Button::Middle | mouse::Button::Right) {
                    interaction.pan = None;
                    return Some(canvas::Action::capture());
                }
                if *button != mouse::Button::Left {
                    return None;
                }
                interaction.pan = None;
                if interaction.resize.take().is_some() || interaction.drag.take().is_some() {
                    return publish(DocMessage::Commit);
                }
                let mut points = interaction.shape.take()?;
                if points.len() == 1 {
                    points.push(points[0]);
                }
                publish(DocMessage::Add {
                    tool: self.state.tool,
                    points,
                })
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = cursor.position_in(bounds)?;
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                publish(DocMessage::Zoom {
                    factor: 1.15_f32.powf(lines),
                    at,
                    size,
                })
            }
            canvas::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. })
                if !self.editing && cursor.is_over(bounds) =>
            {
                use iced::keyboard::Key;
                use iced::keyboard::key::Named;
                match key {
                    Key::Named(Named::Delete) => publish(DocMessage::Delete),
                    Key::Named(Named::Escape) => publish(DocMessage::Select(None)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        interaction: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let scene = self.state.cache.draw(renderer, bounds.size(), |frame| {
            self.paint(frame, bounds.size())
        });
        let mut geometry = vec![scene];
        if let Some(points) = &interaction.shape {
            let mut frame = Frame::new(renderer, bounds.size());
            self.paint_preview(&mut frame, bounds.size(), points);
            geometry.push(frame.into_geometry());
        }
        geometry
    }

    fn mouse_interaction(
        &self,
        interaction: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if interaction.drag.is_some() || interaction.pan.is_some() || interaction.resize.is_some() {
            return mouse::Interaction::Grabbing;
        }
        let Some(at) = cursor.position_in(bounds) else {
            return mouse::Interaction::default();
        };
        if self.state.tool != Tool::Select {
            return mouse::Interaction::Crosshair;
        }
        let size = bounds.size();
        if self.on_handle(at, size).is_some() {
            return mouse::Interaction::ResizingDiagonallyDown;
        }
        let world = self.camera(size).to_world(at, size);
        if self
            .state
            .scene
            .hit(world, 6.0 / self.camera(size).zoom)
            .is_some()
        {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl Samar {
    fn palette(&self) -> Palette {
        let colors = &self.theme.colors;
        Palette {
            text: style::color(colors.fg),
            accent: style::color(colors.accent),
            line: style::color(colors.border),
        }
    }

    /// Obsah tabu s dokumentem.
    pub(crate) fn doc_view(&self, path: &str) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let notice = |message: String| -> Element<'_, Message> {
            container(self.label(message, colors.muted))
                .padding(16)
                .into()
        };
        let Some(kind) = DocumentKind::of(path) else {
            return notice("Neznámý druh souboru.".to_owned());
        };
        if !self.module_on(Self::document_module(kind)) {
            return notice(
                "Modul tohoto dokumentu je vypnutý (Nastavení → Kresby a dokumenty).".to_owned(),
            );
        }
        match self.docs.docs.get(path) {
            None => notice("Načítám…".to_owned()),
            Some(Content::Failed(message)) => notice(format!("{path}: {message}")),
            Some(Content::Drawing(state)) => self.drawing_view(path, state),
            Some(Content::Pdf(state)) => self.pdf_view(state),
            Some(Content::Epub(state)) => self.epub_view(state),
        }
    }

    fn drawing_view<'a>(&'a self, path: &str, state: &'a DrawingState) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let msg = Message::Doc;
        let mut tools = row![].spacing(12).align_y(iced::Alignment::Center);
        for tool in state.doc.tools() {
            tools = tools.push(self.small_link(
                tool.label(),
                state.tool == *tool,
                msg(DocMessage::Tool(*tool)),
            ));
        }
        let mut actions = row![].spacing(12).align_y(iced::Alignment::Center);
        if state.kind == DocumentKind::Canvas {
            actions = actions.push(self.small_link(
                "+ Soubor",
                false,
                Message::OpenOverlay(OverlayKind::CanvasCard),
            ));
        }
        // „Smazat“ je v liště vždy (bez výběru neaktivní) a poslední, aby se ostatní tlačítka
        // po výběru neposouvala (#141).
        let delete = {
            let theme = self.theme.clone();
            button(
                text("Smazat")
                    .font(self.ui_font.font)
                    .size(self.theme.font.size),
            )
            .padding([2, 0])
            .on_press_maybe(state.selected.is_some().then(|| msg(DocMessage::Delete)))
            .style(move |_, status| style::flat_button(&theme, false, status))
        };
        actions = actions
            .push(self.small_link("Zpět", false, msg(DocMessage::Undo)))
            .push(self.small_link("Vpřed", false, msg(DocMessage::Redo)))
            .push(self.small_link("Celé", state.fit, msg(DocMessage::Fit)))
            .push(delete);
        let name = path.rsplit('/').next().unwrap_or(path);
        // Úzké okno: lišta se zalomí na další řádek, žádná akce nezmizí za okrajem.
        let header = row![
            self.label(name.to_owned(), colors.accent),
            Space::new().width(Length::Fixed(8.0)),
            tools,
            Space::new().width(Length::Fixed(16.0)),
            actions,
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .wrap()
        .vertical_spacing(4.0);
        let editing = self
            .docs
            .editing
            .as_ref()
            .filter(|editing| editing.path == path);
        let mut body = column![container(header).padding([6, 12])].spacing(0);
        if let Some(editing) = editing {
            let label = match editing.target {
                EditTarget::Existing(_) => "Text:",
                EditTarget::New(_) => "Nový text:",
            };
            let input = text_input("", &editing.text)
                .style(style::input(&self.theme))
                .id(edit_id())
                .font(self.ui_font.font)
                .size(self.theme.font.size)
                .padding([3, 6])
                .on_input(move |v| msg(DocMessage::EditInput(v)))
                .on_submit(msg(DocMessage::EditSubmit));
            body = body.push(
                container(
                    row![
                        self.label(label, colors.muted),
                        input,
                        self.small_link("OK", true, msg(DocMessage::EditSubmit)),
                        self.small_link("Zrušit", false, msg(DocMessage::EditCancel)),
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center),
                )
                .padding([2, 12]),
            );
        }
        let program = DocCanvas {
            state,
            palette: self.palette(),
            editing: editing.is_some(),
        };
        body.push(
            canvas::Canvas::new(program)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .into()
    }

    /// Panel anotací čtečky: nová anotace a seznam všech.
    fn notes_panel(&self, notes: &Notes, here: Location) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let msg = Message::Doc;
        let input = |placeholder: &str, value: &str, on: fn(String) -> DocMessage| {
            text_input(placeholder, value)
                .style(style::input(&self.theme))
                .font(self.ui_font.font)
                .size(self.theme.font.size)
                .padding([3, 6])
                .on_input(move |v| Message::Doc(on(v)))
        };
        let mut panel = column![
            self.label("Anotace", colors.accent),
            input("Citace (volitelná)", &notes.quote, DocMessage::QuoteInput),
            input("Komentář", &notes.comment, DocMessage::CommentInput)
                .on_submit(msg(DocMessage::AnnotationAdd)),
            self.small_link("Přidat anotaci", true, msg(DocMessage::AnnotationAdd)),
            self.small_link(
                "Otevřít poznámku s anotacemi",
                false,
                msg(DocMessage::OpenAnnotations)
            ),
        ]
        .spacing(8);
        let mut list = column![].spacing(10);
        for (index, annotation) in notes.annotations.entries().iter().enumerate() {
            let place = match annotation.location {
                Location::Page(n) => format!("Strana {n}"),
                Location::Chapter(n) => format!("Kapitola {n}"),
            };
            let mut entry = column![row![
                self.small_link(
                    &place,
                    annotation.location == here,
                    msg(DocMessage::AnnotationGo(index))
                ),
                Space::new().width(Length::Fill),
                self.small_link("×", false, msg(DocMessage::AnnotationRemove(index))),
            ]]
            .spacing(2);
            if !annotation.quote.is_empty() {
                entry = entry.push(self.label(format!("„{}“", annotation.quote), colors.muted));
            }
            if !annotation.comment.is_empty() {
                entry = entry.push(self.label(annotation.comment.clone(), colors.fg));
            }
            list = list.push(entry);
        }
        panel = panel.push(scrollable(list).height(Length::Fill));
        container(panel)
            .padding(12)
            .width(Length::Fixed(300.0))
            .height(Length::Fill)
            .into()
    }

    fn pdf_view(&self, state: &PdfState) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let msg = Message::Doc;
        let pages = state.pdf.page_count();
        // Tlačítka mají tooltip, návrat na 100 % se nepíše podruhé jako „100 %“ (UX-37).
        let header = row![
            self.with_tip(
                self.small_link(
                    "‹",
                    false,
                    msg(DocMessage::GoPage(state.page.saturating_sub(1)))
                ),
                "Předchozí strana".to_owned()
            ),
            self.label(format!("Strana {} / {pages}", state.page + 1), colors.fg),
            self.with_tip(
                self.small_link("›", false, msg(DocMessage::GoPage(state.page + 1))),
                "Další strana".to_owned()
            ),
            Space::new().width(Length::Fixed(16.0)),
            self.with_tip(
                self.small_link("−", false, msg(DocMessage::PdfZoom(state.zoom / 1.25))),
                "Zmenšit".to_owned()
            ),
            self.label(
                if state.fit {
                    "na šířku".to_owned()
                } else {
                    format!("{:.0} %", state.zoom * 100.0)
                },
                colors.muted
            ),
            self.with_tip(
                self.small_link("+", false, msg(DocMessage::PdfZoom(state.zoom * 1.25))),
                "Zvětšit".to_owned()
            ),
            self.with_tip(
                self.small_link("Šířka", state.fit, msg(DocMessage::PdfFit)),
                "Stránka na šířku panelu".to_owned()
            ),
            self.with_tip(
                self.small_link("Původní", false, msg(DocMessage::PdfZoom(1.0))),
                "Původní velikost (100 %)".to_owned()
            ),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        let page: Element<'_, Message> = match &state.image {
            Some(page) if state.fit => {
                // Na šířku: obrázek se zmenší (nebo zvětší) na šířku panelu, poměr stran drží.
                let picture = image(page.handle.clone())
                    .width(Length::Fill)
                    .content_fit(iced::ContentFit::Contain);
                scrollable(container(picture).padding(8))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
            Some(page) => {
                let picture = image(page.handle.clone())
                    .width(Length::Fixed(page.size.width))
                    .height(Length::Fixed(page.size.height));
                scrollable(container(picture).padding(8))
                    .direction(scrollable::Direction::Both {
                        vertical: scrollable::Scrollbar::default(),
                        horizontal: scrollable::Scrollbar::default(),
                    })
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
            None => container(self.label("Vykresluji stranu…", colors.muted))
                .padding(16)
                .into(),
        };
        let here = Location::Page(state.page as u32 + 1);
        column![
            container(header).padding([6, 12]),
            row![page, self.notes_panel(&state.notes, here)].height(Length::Fill),
        ]
        .into()
    }

    fn epub_view(&self, state: &EpubState) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let msg = Message::Doc;
        let font = self.docs.options.font_size;
        let chapters = state.epub.chapters.len();
        let mut toc = column![].spacing(4);
        for (index, chapter) in state.epub.chapters.iter().enumerate() {
            toc = toc.push(self.small_link(
                &chapter.title,
                index == state.chapter,
                msg(DocMessage::GoChapter(index)),
            ));
        }
        let header = row![
            self.small_link(
                "‹",
                false,
                msg(DocMessage::GoChapter(state.chapter.saturating_sub(1)))
            ),
            self.label(
                format!("Kapitola {} / {chapters}", state.chapter + 1),
                colors.fg
            ),
            self.small_link("›", false, msg(DocMessage::GoChapter(state.chapter + 1))),
            Space::new().width(Length::Fixed(16.0)),
            self.label(
                format!("{} — {}", state.epub.title, state.epub.author),
                colors.muted
            ),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        let mut page = column![].spacing(font * 0.7).max_width(760);
        if let Some(chapter) = state.epub.chapters.get(state.chapter) {
            for block in &chapter.blocks {
                let (size, color) = match block.kind {
                    BlockKind::Heading(level) => {
                        (font * (1.7 - 0.12 * f32::from(level.min(6))), colors.accent)
                    }
                    BlockKind::Quote | BlockKind::Code => (font * 0.95, colors.muted),
                    _ => (font, colors.fg),
                };
                let content = match block.kind {
                    BlockKind::ListItem => format!("•  {}", block.text),
                    _ => block.text.clone(),
                };
                let mut line = text(content)
                    .font(self.ui_font.font)
                    .size(size)
                    .color(style::color(color));
                if block.kind == BlockKind::Code {
                    line = line.font(iced::Font::MONOSPACE);
                }
                page = page.push(
                    row![
                        container(line).width(Length::Fill),
                        self.small_link(
                            "✎",
                            false,
                            msg(DocMessage::QuoteBlock(block.text.clone()))
                        ),
                    ]
                    .spacing(8),
                );
            }
        }
        let here = Location::Chapter(state.chapter as u32 + 1);
        column![
            container(header).padding([6, 12]),
            row![
                container(scrollable(toc))
                    .width(Length::Fixed(200.0))
                    .padding(8),
                scrollable(container(page).padding([8, 24]))
                    .width(Length::Fill)
                    .height(Length::Fill),
                self.notes_panel(&state.notes, here),
            ]
            .height(Length::Fill),
        ]
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use samar_canvas::{Drawing, ExcalidrawDoc, Scene};

    #[test]
    fn colors_keep_alpha_and_opacity() {
        let c = rgba([255, 0, 0, 255], 0.5);
        assert!((c.a - 0.5).abs() < 1e-3);
        assert!((rgba([0, 0, 0, 128], 1.0).a - 128.0 / 255.0).abs() < 1e-3);
    }

    #[test]
    fn every_shape_of_a_drawing_gets_a_path_or_text() {
        let mut doc = ExcalidrawDoc::empty(false);
        doc.add(Tool::Rect, &[[0.0, 0.0], [100.0, 50.0]], "");
        doc.add(Tool::Ellipse, &[[0.0, 0.0], [100.0, 50.0]], "");
        doc.add(Tool::Diamond, &[[0.0, 0.0], [100.0, 50.0]], "");
        doc.add(Tool::Arrow, &[[0.0, 0.0], [100.0, 50.0]], "");
        doc.add(Tool::Draw, &[[0.0, 0.0], [10.0, 5.0], [20.0, 0.0]], "");
        doc.add(Tool::Text, &[[0.0, 0.0]], "Ahoj");
        let scene: Scene = doc.scene(&|_| None);
        let camera = Camera::default();
        let size = Size::new(800.0, 600.0);
        let paths = scene
            .shapes
            .iter()
            .filter(|s| path_of(s, camera, size).is_some())
            .count();
        assert_eq!(paths, 5);
        assert_eq!(scene.shapes.len(), 6);
    }
}
