use iced::advanced::clipboard::{self, Clipboard};
use iced::advanced::graphics::text::Raw;
use iced::advanced::graphics::text::Renderer as _;
use iced::advanced::image::{Image, Renderer as _};
use iced::advanced::input_method::{self, InputMethod, Preedit};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{Alignment, LineHeight, Renderer as _, Shaping, Text, Wrapping};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Renderer as _, Shell, Widget, mouse};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key};
use iced::{
    Background, Color, Element, Event, Length, Point, Rectangle, Size, Theme, touch, window,
};

use super::touch::{Gesture, Touch};

use samar_core::EditorMode;
use samar_md::StatusKind;

use super::links::HoverLink;
use super::state::{
    Action, Align, Decor, EditorState, Motion, Paint, SERIES_COLORS, ScriptHit, TaskRect, Tone,
    series_colors,
};

/// Účel vstupu, kterým si editor říká o klávesnici. Na Androidu jím kopie winitu pozná pole, které
/// umí rozepsané slovo (preedit) samo; ostatním polím posílá rozepsaný text rovnou jako hotový.
const EDITOR_IME_PURPOSE: input_method::Purpose = if cfg!(target_os = "android") {
    input_method::Purpose::Terminal
} else {
    input_method::Purpose::Normal
};

/// Barvy widgetu z tématu.
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    pub text: Color,
    pub cursor: Color,
    pub selection: Color,
    /// Písmo vybraného textu (na `selection`).
    pub selected_text: Color,
    /// Shody hledání a aktuální shoda.
    pub found: Color,
    pub found_current: Color,
    /// Zaškrtávátka úkolů, zdůraznění a titulky calloutů.
    pub task: Color,
    pub muted: Color,
    pub warning: Color,
    pub error: Color,
    /// Orámování bloku kódu.
    pub border: Color,
    /// Pozadí editoru (diagramy ho používají pod popisky hran).
    pub background: Color,
}

impl Colors {
    fn tone(&self, tone: Tone) -> Color {
        match tone {
            Tone::Normal => self.text,
            Tone::Muted => self.muted,
            Tone::Accent => self.task,
            Tone::Warning => self.warning,
            Tone::Error => self.error,
        }
    }

    /// Barvy řad grafu: první je zvýraznění motivu, další mají kontrast vůči pozadí.
    fn series(&self) -> [Color; SERIES_COLORS] {
        series_colors(self.task, self.background)
    }
}

/// Části obdélníku `area`, které neleží v žádném z `holes` (text mimo výběr).
fn outside(area: Rectangle, holes: &[Rectangle]) -> Vec<Rectangle> {
    let mut parts = vec![area];
    for hole in holes {
        let mut next = Vec::with_capacity(parts.len() + 3);
        for part in parts {
            let Some(common) = part.intersection(hole) else {
                next.push(part);
                continue;
            };
            let (right, bottom) = (part.x + part.width, part.y + part.height);
            let (hole_right, hole_bottom) = (common.x + common.width, common.y + common.height);
            let pieces = [
                (part.x, part.y, right, common.y),
                (part.x, common.y, common.x, hole_bottom),
                (hole_right, common.y, right, hole_bottom),
                (part.x, hole_bottom, right, bottom),
            ];
            next.extend(
                pieces
                    .into_iter()
                    .filter(|(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
                    .map(|(x0, y0, x1, y1)| {
                        Rectangle::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0))
                    }),
            );
        }
        parts = next;
    }
    parts
}

/// Nakreslí zaškrtávátko podle druhu stavu: prázdné (k udělání), plné (hotovo), z poloviny
/// plné (rozpracováno), s vodorovnou čárou (zrušeno), s tečkou (jiný vlastní stav) a tlumené
/// (není úkol). Blokovaný úkol má orámování barvou varování.
fn draw_task(
    renderer: &mut iced::Renderer,
    colors: &Colors,
    task: &TaskRect,
    origin: iced::Vector,
    font: iced::Font,
) {
    let rect = task.rect + origin;
    let border = if task.blocked {
        colors.warning
    } else if matches!(task.kind, StatusKind::Cancelled | StatusKind::NonTask) {
        colors.muted
    } else {
        colors.task
    };
    renderer.fill_quad(
        Quad {
            bounds: rect,
            border: iced::Border {
                color: border,
                width: 1.5,
                radius: 3.0.into(),
            },
            ..Quad::default()
        },
        Background::Color(if task.checked() {
            colors.task
        } else {
            Color::TRANSPARENT
        }),
    );
    let inner = |x: f32, y: f32, width: f32, height: f32| Rectangle {
        x: rect.x + rect.width * x,
        y: rect.y + rect.height * y,
        width: rect.width * width,
        height: rect.height * height,
    };
    let mark = match task.kind {
        StatusKind::InProgress => Some((inner(0.0, 0.0, 0.5, 1.0), colors.task, 3.0)),
        StatusKind::Cancelled => Some((inner(0.2, 0.44, 0.6, 0.12), colors.muted, 0.0)),
        StatusKind::Todo | StatusKind::NonTask if task.status != ' ' => {
            // Vlastní stav (`>`, `<`, `?`, `!`…) má v rámečku svůj znak, ať jsou stavy
            // rozlišitelné (UX-11).
            renderer.fill_text(
                Text {
                    content: status_glyph(task.status).to_string(),
                    bounds: rect.size(),
                    size: (rect.height * 0.9).into(),
                    line_height: LineHeight::Absolute(rect.height.into()),
                    font,
                    align_x: Alignment::Center,
                    align_y: iced::alignment::Vertical::Center,
                    shaping: Shaping::Advanced,
                    wrapping: Wrapping::None,
                },
                Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0),
                border,
                rect,
            );
            None
        }
        _ => None,
    };
    if let Some((bounds, color, radius)) = mark {
        renderer.fill_quad(
            Quad {
                bounds,
                border: iced::Border {
                    radius: radius.into(),
                    ..iced::Border::default()
                },
                ..Quad::default()
            },
            Background::Color(color),
        );
    }
}

/// Znak, který se kreslí v zaškrtávátku vlastního stavu: šipky místo `>` a `<` (odloženo,
/// naplánováno), jinak znak stavu.
fn status_glyph(status: char) -> char {
    match status {
        '>' => '›',
        '<' => '‹',
        other => other,
    }
}

/// Editor textu, který kreslí [`EditorState`] a vstup posílá zpět jako [`Action`].
/// Widget editoru. Stisk, který má v mapě kláves `keymap` akci, editor nezpracuje a nechá ho
/// aplikaci, takže zkratka z `[keys]` platí i s fokusem v editoru (#213).
pub fn editor<'a, Message: 'a>(
    state: &'a EditorState,
    colors: Colors,
    keymap: &'a samar_core::Keymap,
    on_action: impl Fn(Action) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(EditorWidget {
        state,
        colors,
        keymap,
        active: true,
        on_action: Box::new(on_action),
    })
}

/// Editor neaktivní poloviny rozděleného okna: reaguje na myš, klávesnici nikdy nemá.
pub fn inactive_editor<'a, Message: 'a>(
    state: &'a EditorState,
    colors: Colors,
    keymap: &'a samar_core::Keymap,
    on_action: impl Fn(Action) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(EditorWidget {
        state,
        colors,
        keymap,
        active: false,
        on_action: Box::new(on_action),
    })
}

struct EditorWidget<'a, Message> {
    state: &'a EditorState,
    colors: Colors,
    keymap: &'a samar_core::Keymap,
    /// Patří editoru klávesnice, když ji nemá nic jiného? Neaktivní polovině okna ne.
    active: bool,
    on_action: Box<dyn Fn(Action) -> Message + 'a>,
}

impl<Message> EditorWidget<'_, Message> {
    /// Píše se do tohoto editoru? Jinak ani neukazuje kurzor.
    fn has_keyboard(&self) -> bool {
        self.active && !self.state.is_suspended()
    }

    /// Hlavička sbalitelného calloutu pod bodem (relativním k widgetu): řádek hlavičky.
    fn fold_at(&self, point: Point) -> Option<usize> {
        self.state
            .decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::Label {
                    rect,
                    fold: Some(line),
                    ..
                } if rect.contains(point) => Some(line),
                _ => None,
            })
    }

    /// Položka obsahu (` ```toc `) pod bodem: řádek nadpisu, na který vede.
    fn toc_at(&self, point: Point) -> Option<usize> {
        self.state
            .decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::TocEntry { rect, line, .. } if rect.contains(point) => Some(line),
                _ => None,
            })
    }

    /// Úkol ve výsledku bloku `tasks` pod bodem: akce přepnutí (na zaškrtávátku) nebo otevření.
    fn query_task_at(&self, point: Point) -> Option<Action> {
        self.state
            .decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::TaskEntry {
                    check,
                    path,
                    line,
                    source,
                    ..
                } if check.contains(point) => Some(Action::QueryToggle {
                    path,
                    line,
                    text: source,
                }),
                Decor::TaskEntry {
                    rect, path, line, ..
                } if rect.contains(point) => Some(Action::QueryOpen { path, line }),
                _ => None,
            })
    }

    /// Odkaz, tlačítko nebo pole výstupu skriptu pod bodem.
    fn script_hit_at(&self, point: Point) -> Option<ScriptHit> {
        self.state
            .decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::Hit { rect, hit } if rect.contains(point) => Some(hit),
                _ => None,
            })
    }

    /// Tlačítko „kopírovat“ pod bodem (relativním k widgetu): řádek úvodní ohrady bloku.
    fn copy_at(&self, point: Point) -> Option<usize> {
        self.state
            .decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::Copy { rect, line, .. } if rect.contains(point) => Some(line),
                _ => None,
            })
    }

    /// Zaškrtávátko úkolu pod bodem (relativním k widgetu).
    fn task_at(&self, point: Point) -> Option<TaskRect> {
        self.state
            .task_boxes()
            .into_iter()
            .find(|task| task.rect.contains(point))
    }
}

/// Stav widgetu, který patří do stromu (ne do modelu): fokus, tažení myší, IME.
#[derive(Debug)]
struct Local {
    /// Poslední viděné [`super::remote::generation`]: změna přepočítá sazbu obrázků.
    remote_images: usize,
    focused: bool,
    dragging: bool,
    last_click: Option<mouse::Click>,
    preedit: Option<Preedit>,
    shift: bool,
    ctrl: bool,
    /// Poslední vyřízená žádost o fokus (`EditorState::focus_epoch`).
    focus_epoch: u64,
    /// Odkaz pod myší, který čeká na náhled (nebo ho už ukázal).
    hover: Option<Hover>,
    /// Dotyk prstem (Android).
    touch: Touch,
    /// Kde dlouhý stisk (a tažení po něm) skončil; po zvednutí prstu tam otevře menu.
    menu_at: Option<Point>,
    /// Tažení jezdce posuvníku: kde v jezdci (px od jeho horního okraje) ho myš drží.
    thumb_grab: Option<f32>,
    /// Tažení vodorovného posuvníku: poslední vodorovná poloha myši v okně.
    hthumb_at: Option<f32>,
    /// Poslední poloha myši při tažení výběru (v okně): za okrajem editor sám roluje.
    drag_at: Option<Point>,
    /// Stisk uvnitř výběru: tažení výběr přesune (#214). `Some` drží bod stisku a zda se už
    /// myš pohnula.
    moving: Option<(Point, bool)>,
}

#[derive(Debug)]
struct Hover {
    chars: std::ops::Range<usize>,
    link: samar_md::Link,
    point: Point,
    since: std::time::Instant,
    /// Náhled už byl ohlášen aplikaci.
    shown: bool,
}

impl Default for Local {
    fn default() -> Self {
        // Editor je jediný vstupní prvek, takže píše hned po startu.
        Self {
            remote_images: super::remote::generation()
                .wrapping_add(super::images::svg_generation()),
            focused: true,
            dragging: false,
            last_click: None,
            preedit: None,
            shift: false,
            ctrl: false,
            hover: None,
            touch: Touch::default(),
            menu_at: None,
            thumb_grab: None,
            hthumb_at: None,
            drag_at: None,
            moving: None,
            focus_epoch: 0,
        }
    }
}

impl<Message> EditorWidget<'_, Message> {
    /// Předá událost prstu automatu gest; vrací, co z ní vzniklo. Při stisku naplánuje kontrolu
    /// dlouhého stisku.
    fn touch_gestures(
        &self,
        tree: &mut Tree,
        event: &Event,
        bounds: Rectangle,
        shell: &mut Shell<'_, Message>,
    ) -> Vec<Gesture> {
        let local = tree.state.downcast_mut::<Local>();
        let now = std::time::Instant::now();
        // Editor si nechá jen prst, který začal v jeho ploše. Zvednutí prstu jinde (tlačítko
        // „Příkazy“ ve stavovém řádku pod editorem) musí dojít k prvkům za ním.
        let owned = match event {
            Event::Touch(touch::Event::FingerPressed { position, .. }) => {
                bounds.contains(*position)
            }
            Event::Touch(
                touch::Event::FingerMoved { id, .. }
                | touch::Event::FingerLifted { id, .. }
                | touch::Event::FingerLost { id, .. },
            ) => local.touch.tracks(id.0),
            _ => false,
        };
        let gestures = match event {
            Event::Touch(touch::Event::FingerPressed { id, position }) => {
                if !owned {
                    local.focused = false;
                    return Vec::new();
                }
                local.focused = true;
                local
                    .touch
                    .pressed(id.0, relative_to(bounds, *position), now);
                Vec::new()
            }
            Event::Touch(touch::Event::FingerMoved { id, position }) => {
                local.touch.moved(id.0, relative_to(bounds, *position), now)
            }
            Event::Touch(touch::Event::FingerLifted { id, position }) => {
                local
                    .touch
                    .released(id.0, relative_to(bounds, *position), now)
            }
            Event::Touch(touch::Event::FingerLost { id, .. }) => {
                if local.touch.cancelled(id.0) {
                    vec![Gesture::SelectEnd]
                } else {
                    Vec::new()
                }
            }
            Event::Window(window::Event::RedrawRequested(at)) if local.touch.is_down() => {
                local.touch.tick(*at)
            }
            _ => return Vec::new(),
        };
        if let Some(due) = local.touch.long_press_due() {
            shell.request_redraw_at(due);
        }
        if owned {
            shell.capture_event();
        }
        gestures
    }

    /// Stisk nebo uvolnění levého tlačítka myši v bodě `point` (vzhledem k prvku).
    #[allow(clippy::too_many_arguments)] // předává se vše, co potřebuje `Widget::update`
    fn mouse_at(
        &mut self,
        point: Point,
        press: bool,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let event = Event::Mouse(if press {
            mouse::Event::ButtonPressed(mouse::Button::Left)
        } else {
            mouse::Event::ButtonReleased(mouse::Button::Left)
        });
        let at = Point::new(point.x + bounds.x, point.y + bounds.y);
        self.update(
            tree,
            &event,
            layout,
            mouse::Cursor::Available(at),
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    /// Provede gesto: klepnutí a dlouhý stisk jako kliky myši (aby platily i úkoly, odkazy a bloky),
    /// tažení jako posun nebo rozšíření výběru, švihnutí jako akci pro aplikaci.
    #[allow(clippy::too_many_arguments)] // předává se vše, co potřebuje `Widget::update`
    fn apply_gesture(
        &mut self,
        gesture: Gesture,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        match gesture {
            Gesture::Tap(point) if self.state.tap_link(self.content(point)).is_some() => {
                shell.publish((self.on_action)(Action::FollowLink(self.content(point))));
                shell.capture_event();
            }
            Gesture::Tap(point) => {
                self.mouse_at(
                    point, true, tree, layout, renderer, clipboard, shell, viewport,
                );
                self.mouse_at(
                    point, false, tree, layout, renderer, clipboard, shell, viewport,
                );
            }
            Gesture::LongPress(point) => {
                // Dva rychlé stisky na témž místě jsou dvojklik: vybere slovo.
                self.mouse_at(
                    point, true, tree, layout, renderer, clipboard, shell, viewport,
                );
                self.mouse_at(
                    point, true, tree, layout, renderer, clipboard, shell, viewport,
                );
                tree.state.downcast_mut::<Local>().menu_at = Some(point);
            }
            Gesture::Select(point) => {
                tree.state.downcast_mut::<Local>().menu_at = Some(point);
                shell.publish((self.on_action)(Action::Drag(self.content(point))));
            }
            Gesture::SelectEnd => {
                // Po zvednutí prstu z dlouhého stisku nabídne menu s výběrem (kopírovat…).
                let menu_at = tree.state.downcast_mut::<Local>().menu_at.take();
                self.mouse_at(
                    Point::ORIGIN,
                    false,
                    tree,
                    layout,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                );
                if let Some(point) = menu_at {
                    let bounds = layout.bounds();
                    let window = Point::new(point.x + bounds.x, point.y + bounds.y);
                    let point = self.content(point);
                    shell.publish((self.on_action)(Action::ContextMenu { point, window }));
                }
            }
            Gesture::Scroll(dy) => shell.publish((self.on_action)(Action::Scroll(-dy))),
            Gesture::Swipe(direction) => shell.publish((self.on_action)(Action::Swipe(direction))),
        }
    }
}

/// Šířka posuvníku u pravého okraje editoru.
/// Rezerva šířky pro text, který se nemá zalomit (viz `Decor::Text`).
const NO_WRAP_ROOM: f32 = 4096.0;
const SCROLLBAR_WIDTH: f32 = 8.0;
/// Mezera mezi textem a posuvníkem: posuvník nepřekryje text ani tlačítko „Kopírovat“ (UX-15).
const SCROLLBAR_GAP: f32 = SCROLLBAR_WIDTH + 4.0;

/// Plocha sazby: šířka widgetu bez pruhu posuvníku vpravo.
fn text_area(size: Size) -> Size {
    Size::new((size.width - SCROLLBAR_GAP).max(1.0), size.height)
}
/// Nejmenší výška jezdce posuvníku.
const MIN_THUMB: f32 = 24.0;
/// Výška ukazatele polohy posouvané tabulky nebo bloku kódu (ADR 0053).
const BAND_THUMB: f32 = 3.0;
/// Jak často editor roluje, když myš s tlačítkem stojí za jeho okrajem.
const EDGE_SCROLL_EVERY: std::time::Duration = std::time::Duration::from_millis(30);

/// O kolik pixelů posunout, když tažení výběru vyjelo nad nebo pod editor (0 = uvnitř).
fn edge_scroll(bounds: Rectangle, at: Point) -> f32 {
    if at.y < bounds.y {
        -(bounds.y - at.y).clamp(4.0, 40.0)
    } else if at.y > bounds.y + bounds.height {
        (at.y - bounds.y - bounds.height).clamp(4.0, 40.0)
    } else {
        0.0
    }
}

/// Bod okna vzhledem k levému hornímu rohu prvku.
fn relative_to(bounds: Rectangle, point: Point) -> Point {
    Point::new(point.x - bounds.x, point.y - bounds.y)
}

impl<Message> EditorWidget<'_, Message> {
    /// Bod vzhledem k prvku převedený na souřadnice obsahu (přičte vodorovný posun editoru
    /// a posun tabulky nebo bloku kódu pod bodem, ADR 0053).
    fn content(&self, point: Point) -> Point {
        Point::new(
            point.x + self.state.horizontal_scroll() + self.state.band_shift_at(point.y),
            point.y,
        )
    }

    /// Dráha a jezdec vodorovného posuvníku u spodního okraje; `None` při zalamování
    /// nebo když se viditelné řádky vejdou.
    fn horizontal_scrollbar_rects(&self, bounds: Rectangle) -> Option<(Rectangle, Rectangle)> {
        let (start, size) = self.state.horizontal_scrollbar()?;
        let track = Rectangle::new(
            Point::new(bounds.x, bounds.y + bounds.height - SCROLLBAR_WIDTH),
            Size::new(bounds.width - SCROLLBAR_WIDTH, SCROLLBAR_WIDTH),
        );
        let width = (size * track.width).clamp(MIN_THUMB.min(track.width), track.width);
        let left = (track.x + start * track.width).min(track.x + track.width - width);
        let thumb = Rectangle::new(
            Point::new(left, track.y + 1.0),
            Size::new(width, SCROLLBAR_WIDTH - 2.0),
        );
        Some((track, thumb))
    }

    /// Dráha a jezdec posuvníku v okně; `None`, když se dokument celý vejde.
    fn scrollbar_rects(&self, bounds: Rectangle) -> Option<(Rectangle, Rectangle)> {
        let (start, size) = self.state.scrollbar()?;
        let track = Rectangle::new(
            Point::new(bounds.x + bounds.width - SCROLLBAR_WIDTH, bounds.y),
            Size::new(SCROLLBAR_WIDTH, bounds.height),
        );
        let height = (size * track.height).clamp(MIN_THUMB.min(track.height), track.height);
        let top = (track.y + start * track.height).min(track.y + track.height - height);
        let thumb = Rectangle::new(
            Point::new(track.x + 1.0, top),
            Size::new(SCROLLBAR_WIDTH - 2.0, height),
        );
        Some((track, thumb))
    }

    /// Zlomek dokumentu, kam posuvník míří, když je horní okraj jezdce na `top` (v okně).
    fn scrollbar_fraction(track: Rectangle, top: f32) -> f32 {
        ((top - track.y) / track.height).clamp(0.0, 1.0)
    }

    /// Nakreslí vysázený obsah embedu (#271): sazbu, podbarvení, dekorace, obrázky a úkoly
    /// vnořeného editoru `preview` do plochy `area` (v okně), oříznuté na `area` a `bounds`.
    /// Vnořené embedy se kreslí stejně, s vlastním náhledem.
    fn draw_embedded(
        &self,
        renderer: &mut iced::Renderer,
        preview: &EditorState,
        area: Rectangle,
        bounds: Rectangle,
    ) {
        let Some(clip) = area.intersection(&bounds) else {
            return;
        };
        let origin = iced::Vector::new(area.x, area.y);
        for (rect, color) in preview.fill_rects() {
            renderer.fill_quad(
                Quad {
                    bounds: rect + origin,
                    border: iced::Border {
                        radius: 2.0.into(),
                        ..iced::Border::default()
                    },
                    ..Quad::default()
                },
                Background::Color(color),
            );
        }
        renderer.fill_raw(Raw {
            buffer: preview.raw_buffer(),
            position: Point::new(area.x, area.y),
            color: self.colors.text,
            clip_bounds: clip,
        });
        for decor in preview.decorations() {
            match decor {
                Decor::Embed { rect, key } => {
                    if let Some(inner) = preview.embed_preview(&key) {
                        self.draw_embedded(renderer, inner, rect + origin, clip);
                    }
                }
                Decor::Layer => {}
                decor => self.draw_decor(renderer, decor, clip, origin),
            }
        }
        for (rect, image) in preview.image_rects() {
            renderer.draw_image(Image::new(image.handle), rect + origin, clip);
        }
        // Zaškrtávátko u levého okraje náhledu může začínat kousek vlevo od plochy (je
        // vystředěné na šířku značky `[ ]`): stačí, když do plochy zasahuje.
        for task in preview.task_boxes() {
            if (task.rect + origin).intersects(&clip) {
                draw_task(renderer, &self.colors, &task, origin, self.state.font());
            }
        }
    }

    /// Nakreslí jednu dekoraci (panel, text, obrázek…) posunutou o `offset` a oříznutou na `bounds`.
    fn draw_decor(
        &self,
        renderer: &mut iced::Renderer,
        decor: Decor,
        bounds: Rectangle,
        offset: iced::Vector,
    ) {
        match decor {
            Decor::Rule(rect) => renderer.fill_quad(
                Quad {
                    bounds: rect + offset,
                    ..Quad::default()
                },
                Background::Color(self.colors.muted),
            ),
            Decor::Grid(rect) => renderer.fill_quad(
                Quad {
                    bounds: rect + offset,
                    ..Quad::default()
                },
                Background::Color(self.colors.border),
            ),
            Decor::Squiggle(rect) => renderer.fill_quad(
                Quad {
                    bounds: rect + offset,
                    ..Quad::default()
                },
                Background::Color(self.colors.error),
            ),
            Decor::Dot(rect) => renderer.fill_quad(
                Quad {
                    bounds: rect + offset,
                    border: iced::Border {
                        radius: (rect.width / 2.0).into(),
                        ..iced::Border::default()
                    },
                    ..Quad::default()
                },
                Background::Color(self.colors.task),
            ),
            Decor::Bar(rect, tone) => renderer.fill_quad(
                Quad {
                    bounds: rect + offset,
                    ..Quad::default()
                },
                Background::Color(self.colors.tone(tone)),
            ),
            Decor::Panel(rect) => renderer.fill_quad(
                Quad {
                    bounds: rect + offset,
                    border: iced::Border {
                        color: self.colors.border,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Quad::default()
                },
                Background::Color(Color::TRANSPARENT),
            ),
            Decor::TocEntry { rect, text, .. } => {
                renderer.fill_text(
                    Text {
                        content: text,
                        bounds: rect.size(),
                        size: self.state.font_size().into(),
                        line_height: LineHeight::Absolute(rect.height.into()),
                        font: self.state.font(),
                        align_x: Alignment::Left,
                        align_y: iced::alignment::Vertical::Center,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::None,
                    },
                    Point::new(rect.x, rect.y + rect.height / 2.0) + offset,
                    self.colors.tone(Tone::Accent),
                    bounds,
                );
            }
            Decor::Copy {
                rect, text, done, ..
            } => {
                renderer.fill_text(
                    Text {
                        content: text,
                        bounds: rect.size(),
                        size: (self.state.font_size() * 0.85).into(),
                        line_height: LineHeight::Absolute(rect.height.into()),
                        font: self.state.font(),
                        align_x: Alignment::Right,
                        align_y: iced::alignment::Vertical::Center,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::None,
                    },
                    Point::new(rect.x + rect.width - 8.0, rect.y + rect.height / 2.0) + offset,
                    self.colors
                        .tone(if done { Tone::Accent } else { Tone::Muted }),
                    bounds,
                );
            }
            Decor::TaskEntry {
                rect,
                check,
                text,
                backlink,
                status,
                kind,
                blocked,
                ..
            } => {
                let task = TaskRect {
                    rect: check,
                    index: 0,
                    status,
                    kind,
                    blocked,
                };
                draw_task(renderer, &self.colors, &task, offset, self.state.font());
                let gap = self.state.font_size() * 0.5;
                let small = self.state.font_size() * 0.85;
                // Odkaz na poznámku vpravo, text úkolu do zbylého místa.
                let link_width = backlink
                    .as_ref()
                    .map_or(0.0, |b| b.chars().count() as f32 * small * 0.55 + gap);
                let text_width = (rect.width - gap - link_width).max(0.0);
                let color = if kind.is_open() {
                    self.colors.text
                } else {
                    self.colors.muted
                };
                renderer.fill_text(
                    Text {
                        content: text,
                        bounds: Size::new(text_width, rect.height),
                        size: self.state.font_size().into(),
                        line_height: LineHeight::Absolute(rect.height.into()),
                        font: self.state.font(),
                        align_x: Alignment::Left,
                        align_y: iced::alignment::Vertical::Center,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::None,
                    },
                    Point::new(rect.x + gap, rect.y + rect.height / 2.0) + offset,
                    color,
                    Rectangle::new(
                        Point::new(rect.x + gap, rect.y) + offset,
                        Size::new(text_width, rect.height),
                    )
                    .intersection(&bounds)
                    .unwrap_or_default(),
                );
                if let Some(link) = backlink {
                    renderer.fill_text(
                        Text {
                            content: link,
                            bounds: Size::new(link_width, rect.height),
                            size: small.into(),
                            line_height: LineHeight::Absolute(rect.height.into()),
                            font: self.state.font(),
                            align_x: Alignment::Right,
                            align_y: iced::alignment::Vertical::Center,
                            shaping: Shaping::Advanced,
                            wrapping: Wrapping::None,
                        },
                        Point::new(rect.x + rect.width, rect.y + rect.height / 2.0) + offset,
                        self.colors.muted,
                        bounds,
                    );
                }
            }
            Decor::Fill { rect, paint } => {
                let color = match paint {
                    Paint::Tone(tone, alpha) => {
                        let mut color = self.colors.tone(tone);
                        color.a *= alpha;
                        color
                    }
                    Paint::Rgb(color) => color,
                    Paint::Series(index) => self.colors.series()[index % SERIES_COLORS],
                    Paint::Background(alpha) => {
                        let mut color = self.colors.background;
                        color.a *= alpha;
                        color
                    }
                };
                renderer.fill_quad(
                    Quad {
                        bounds: rect + offset,
                        border: iced::Border {
                            radius: 2.0.into(),
                            ..iced::Border::default()
                        },
                        ..Quad::default()
                    },
                    Background::Color(color),
                );
            }
            Decor::Chart {
                rect,
                kind,
                labels,
                series,
            } => {
                let handle = self.state.chart_image(
                    kind,
                    &labels,
                    &series,
                    rect.width,
                    rect.height,
                    &self.colors.series(),
                );
                renderer.draw_image(Image::new(handle), rect + offset, bounds);
            }
            Decor::Picture { rect, handle } => {
                renderer.draw_image(Image::new(handle), rect + offset, bounds);
            }
            Decor::Tile { rect, clip, handle } => {
                let clip = (clip + offset).intersection(&bounds).unwrap_or_default();
                renderer.draw_image(Image::new(handle), rect + offset, clip);
            }
            Decor::Math {
                rect,
                latex,
                display,
                size,
            } => match super::math_cache::math_handle(&latex, display, size, self.colors.text) {
                Some(handle) => {
                    renderer.draw_image(Image::new(handle), rect + offset, bounds);
                }
                None => renderer.fill_text(
                    Text {
                        content: latex,
                        bounds: rect.size(),
                        size: self.state.font_size().into(),
                        line_height: LineHeight::Absolute(rect.height.into()),
                        font: self.state.font(),
                        align_x: Alignment::Left,
                        align_y: iced::alignment::Vertical::Top,
                        shaping: Shaping::Basic,
                        wrapping: Wrapping::None,
                    },
                    rect.position() + offset,
                    self.colors.error,
                    bounds,
                ),
            },
            Decor::Diagram { rect, source, size } => {
                if !super::diagram_cache::draw_diagram(
                    renderer,
                    &source,
                    size,
                    rect + offset,
                    bounds,
                    &self.colors,
                ) {
                    renderer.fill_text(
                        Text {
                            content: source,
                            bounds: rect.size(),
                            size: self.state.font_size().into(),
                            line_height: LineHeight::Absolute(rect.height.into()),
                            font: self.state.font(),
                            align_x: Alignment::Left,
                            align_y: iced::alignment::Vertical::Top,
                            shaping: Shaping::Basic,
                            wrapping: Wrapping::None,
                        },
                        rect.position() + offset,
                        self.colors.error,
                        bounds,
                    );
                }
            }
            Decor::Hit { .. } | Decor::Layer => {}
            Decor::Embed { rect, key } => {
                if let Some(preview) = self.state.embed_preview(&key) {
                    self.draw_embedded(renderer, preview, rect + offset, bounds);
                }
            }
            Decor::Text {
                rect,
                text,
                tone,
                scale,
                bold,
                align,
            } => {
                let mut font = self.state.font();
                if bold {
                    font.weight = iced::font::Weight::Bold;
                }
                // Vykreslení textu zalamuje vždy, `Wrapping::None` na něj neplatí. Sloupec tabulky
                // je široký přesně podle změřeného textu, takže by zaokrouhlení poslalo konec
                // textu na další řádek, který není vidět. Text zarovnaný vlevo proto dostane
                // šířku s rezervou; přesah dál ořezává obdélník níže.
                let (align_x, x, room) = match align {
                    Align::Left => (Alignment::Left, rect.x, rect.width + NO_WRAP_ROOM),
                    Align::Center => (Alignment::Center, rect.x + rect.width / 2.0, rect.width),
                };
                renderer.fill_text(
                    Text {
                        content: text,
                        bounds: Size::new(room, rect.height),
                        size: (self.state.font_size() * scale).into(),
                        line_height: LineHeight::Absolute(rect.height.into()),
                        font,
                        align_x,
                        align_y: iced::alignment::Vertical::Center,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::None,
                    },
                    Point::new(x, rect.y + rect.height / 2.0) + offset,
                    self.colors.tone(tone),
                    rect.intersection(&Rectangle::new(Point::ORIGIN, bounds.size()))
                        .map_or(bounds, |clip| clip + offset)
                        .intersection(&bounds)
                        .unwrap_or_default(),
                );
            }
            Decor::Label {
                rect,
                text,
                tone,
                bold,
                ..
            } => {
                let mut font = self.state.font();
                if bold {
                    font.weight = iced::font::Weight::Bold;
                }
                renderer.fill_text(
                    Text {
                        content: text,
                        bounds: rect.size(),
                        size: self.state.font_size().into(),
                        line_height: LineHeight::Absolute(rect.height.into()),
                        font,
                        align_x: Alignment::Left,
                        align_y: iced::alignment::Vertical::Center,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::None,
                    },
                    // Při zarovnání na střed je `y` střed popisku, ne jeho horní okraj.
                    Point::new(rect.x, rect.y + rect.height / 2.0) + offset,
                    self.colors.tone(tone),
                    bounds,
                );
            }
        }
    }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for EditorWidget<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Local>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Local::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        // Dotyk prstem se převádí na gesta a ta na události myši a akce editoru.
        let gestures = self.touch_gestures(tree, event, layout.bounds(), shell);
        let touch_event = matches!(event, Event::Touch(_));
        for gesture in gestures {
            self.apply_gesture(gesture, tree, layout, renderer, clipboard, shell, viewport);
        }
        if touch_event {
            return;
        }
        let _ = viewport;
        // Klávesy a text, které už zpracoval jiný prvek (pole hledání nad editorem), sem nepatří.
        let local = tree.state.downcast_mut::<Local>();
        if local.focus_epoch != self.state.focus_epoch() {
            local.focus_epoch = self.state.focus_epoch();
            local.focused = true;
        }
        let keyboard_event = matches!(event, Event::Keyboard(_) | Event::InputMethod(_));
        if keyboard_event && (shell.is_event_captured() || !self.has_keyboard()) {
            return;
        }
        let bounds = layout.bounds();
        // Body pro stav editoru jsou v souřadnicích obsahu: bez zalamování se přičte vodorovný posun.
        let shift = self.state.horizontal_scroll();
        // Souřadnice obsahu: přičte vodorovný posun editoru a posun tabulky nebo bloku kódu
        // pod bodem (ADR 0053), viz `content`.
        let bands = self.state.scroll_bands();
        let band_shift = |y: f32| {
            bands
                .iter()
                .find(|band| band.contains_y(y))
                .map_or(0.0, |band| band.shift)
        };
        let relative = |point: Point| {
            let y = point.y - bounds.y;
            Point::new(point.x - bounds.x + shift + band_shift(y), y)
        };
        let content_in = |cursor: mouse::Cursor| {
            cursor
                .position_in(bounds)
                .map(|point| Point::new(point.x + shift + band_shift(point.y), point.y))
        };
        let publish = |shell: &mut Shell<'_, Message>, action: Action| {
            shell.publish((self.on_action)(action));
        };
        let bar = self.scrollbar_rects(bounds);
        let hbar = self.horizontal_scrollbar_rects(bounds);
        let on_hbar =
            hbar.filter(|(track, _)| cursor.position().is_some_and(|p| track.contains(p)));
        let on_bar = bar.filter(|(track, _)| cursor.position().is_some_and(|p| track.contains(p)));

        match event {
            Event::Window(window::Event::RedrawRequested(now))
                if local.dragging
                    && local
                        .drag_at
                        .is_some_and(|at| edge_scroll(bounds, at) != 0.0) =>
            {
                // Tažení výběru za okraj: rolovat a táhnout výběr k okraji, dokud myš stojí venku.
                if let Some(at) = local.drag_at {
                    publish(shell, Action::Scroll(edge_scroll(bounds, at)));
                    let inside = Point::new(
                        at.x.clamp(bounds.x, bounds.x + bounds.width - 1.0),
                        at.y.clamp(bounds.y, bounds.y + bounds.height - 1.0),
                    );
                    publish(shell, Action::Drag(relative(inside)));
                }
                shell.request_redraw_at(*now + EDGE_SCROLL_EVERY);
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if on_hbar.is_some() && on_bar.is_none() =>
            {
                if let (Some((_, thumb)), Some(position)) = (on_hbar, cursor.position()) {
                    if !thumb.contains(position) {
                        // Klik do dráhy: posun o šířku editoru tím směrem.
                        let page = bounds.width * if position.x < thumb.x { -0.9 } else { 0.9 };
                        publish(shell, Action::ScrollHorizontal(page));
                    }
                    local.hthumb_at = Some(position.x);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if local.hthumb_at.is_some() => {
                if let (Some(last), Some((track, thumb))) = (local.hthumb_at, hbar) {
                    // Jezdec ukazuje šířku editoru z celé šířky řádku: posun jezdce o dx px
                    // posune obsah o dx · (celá šířka / šířka dráhy).
                    let total = bounds.width * track.width / thumb.width.max(1.0);
                    let dx = (position.x - last) * total / track.width.max(1.0);
                    if dx.abs() > f32::EPSILON {
                        publish(shell, Action::ScrollHorizontal(dx));
                    }
                }
                local.hthumb_at = Some(position.x);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if on_bar.is_some() => {
                if let (Some((track, thumb)), Some(position)) = (on_bar, cursor.position()) {
                    let grab = if thumb.contains(position) {
                        position.y - thumb.y
                    } else {
                        // Klik do dráhy: jezdec skočí středem pod myš.
                        let grab = thumb.height / 2.0;
                        publish(
                            shell,
                            Action::ScrollTo(Self::scrollbar_fraction(track, position.y - grab)),
                        );
                        grab
                    };
                    local.thumb_grab = Some(grab);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if local.thumb_grab.is_some() => {
                if let (Some(grab), Some((track, _))) = (local.thumb_grab, bar) {
                    publish(
                        shell,
                        Action::ScrollTo(Self::scrollbar_fraction(track, position.y - grab)),
                    );
                }
                shell.capture_event();
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                if let (Some(delay), Some(hover)) = (self.state.preview_delay(), &mut local.hover)
                    && !hover.shown
                {
                    let due = hover.since + delay;
                    if *now >= due {
                        hover.shown = true;
                        publish(
                            shell,
                            Action::Hover(Some(HoverLink {
                                link: hover.link.clone(),
                                anchor: Point::new(
                                    hover.point.x - shift - band_shift(hover.point.y),
                                    hover.point.y,
                                ),
                            })),
                        );
                    } else {
                        shell.request_redraw_at(due);
                    }
                }
                let text_area = text_area(bounds.size());
                if text_area != self.state.viewport() {
                    publish(shell, Action::Resize(text_area));
                }
                // Obrázek z internetu se stáhl: sazba se přepočítá, aby se ukázal.
                // Stejně po dokončení SVG vykresleného na pozadí.
                let generation =
                    super::remote::generation().wrapping_add(super::images::svg_generation());
                if generation != local.remote_images {
                    local.remote_images = generation;
                    publish(shell, Action::RefreshImages);
                }
                // Dlaždice map a obrázky se stahují na pozadí: do dokončení se kreslí znovu.
                if super::tiles::busy() || super::remote::busy() || super::images::svg_busy() {
                    shell.request_redraw_at(*now + std::time::Duration::from_millis(200));
                }
                if local.focused && self.has_keyboard() && self.state.is_editable() {
                    let rect = self.state.cursor_rect().unwrap_or_default();
                    shell.request_input_method(&InputMethod::Enabled {
                        cursor: Rectangle::new(
                            Point::new(
                                bounds.x + rect.x - shift - band_shift(rect.y),
                                bounds.y + rect.y,
                            ),
                            Size::new(1.0, rect.height.max(self.state.line_height())),
                        ),
                        purpose: EDITOR_IME_PURPOSE,
                        preedit: local.preedit.as_ref().map(Preedit::as_ref),
                    });
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let (Some(point), Some(window)) = (content_in(cursor), cursor.position()) {
                    local.focused = true;
                    local.dragging = false;
                    publish(shell, Action::ContextMenu { point, window });
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                match content_in(cursor) {
                    Some(point) => {
                        local.focused = true;
                        local.dragging = true;
                        if let Some(task) = self.task_at(point) {
                            local.dragging = false;
                            publish(shell, Action::ToggleTask(task.index));
                            shell.capture_event();
                            return;
                        }
                        // Úkol v panelu embedu se přepne ve zdrojové poznámce; kurzor ani
                        // zobrazení se nehnou (#281).
                        if let Some((path, line, text)) = self.state.embed_task_at(point) {
                            local.dragging = false;
                            publish(shell, Action::QueryToggle { path, line, text });
                            shell.capture_event();
                            return;
                        }
                        if let Some(line) = self.fold_at(point) {
                            local.dragging = false;
                            publish(shell, Action::ToggleFold(line));
                            shell.capture_event();
                            return;
                        }
                        if let Some(line) = self.toc_at(point) {
                            local.dragging = false;
                            publish(shell, Action::GotoLine(line));
                            shell.capture_event();
                            return;
                        }
                        if let Some(hit) = self.script_hit_at(point) {
                            local.dragging = false;
                            publish(shell, Action::Script(hit));
                            shell.capture_event();
                            return;
                        }
                        if let Some(action) = self.query_task_at(point) {
                            local.dragging = false;
                            publish(shell, action);
                            shell.capture_event();
                            return;
                        }
                        if let Some(line) = self.copy_at(point) {
                            local.dragging = false;
                            if let Some(code) = self.state.code_text(line) {
                                clipboard.write(clipboard::Kind::Standard, code);
                                publish(shell, Action::Copied(line));
                            }
                            shell.capture_event();
                            return;
                        }
                        let click = mouse::Click::new(point, mouse::Button::Left, local.last_click);
                        local.last_click = Some(click);
                        // Stisk ve výběru: tažení ho přesune, puštění na místě je obyčejný klik.
                        let selection = self.state.editor().selection().range();
                        if click.kind() == mouse::click::Kind::Single
                            && !local.shift
                            && !local.ctrl
                            && !selection.is_empty()
                            && self.state.is_editable()
                            && selection.contains(&self.state.index_at(point))
                        {
                            local.dragging = false;
                            local.moving = Some((point, false));
                            shell.capture_event();
                            return;
                        }
                        let action = if local.ctrl && click.kind() == mouse::click::Kind::Single {
                            Action::AddCursor(point)
                        } else {
                            Action::Click {
                                point,
                                kind: click.kind(),
                                extend: local.shift,
                            }
                        };
                        publish(shell, action);
                        shell.capture_event();
                    }
                    None => {
                        local.focused = false;
                        local.preedit = None;
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some((start, moved)) = local.moving.take() {
                    let point = content_in(cursor).unwrap_or(start);
                    let action = if moved {
                        Action::DropSelection {
                            point,
                            copy: local.ctrl,
                        }
                    } else {
                        Action::Click {
                            point,
                            kind: mouse::click::Kind::Single,
                            extend: false,
                        }
                    };
                    publish(shell, action);
                    shell.capture_event();
                }
                // Vybraný text jde do primárního výběru (vložení prostředním tlačítkem).
                if local.dragging {
                    let range = self.state.editor().selection().range();
                    if !range.is_empty() {
                        let text = self.state.editor().buffer().slice(range);
                        clipboard.write(clipboard::Kind::Primary, text);
                    }
                }
                local.dragging = false;
                local.thumb_grab = None;
                local.hthumb_at = None;
                local.drag_at = None;
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if local.moving.is_some() => {
                if let (Some((start, moved)), Some(point)) = (&mut local.moving, content_in(cursor))
                {
                    *moved |= start.distance(point) > 4.0;
                }
                shell.capture_event();
            }
            Event::Window(window::Event::FileDropped(path)) => {
                if let Some(point) = content_in(cursor) {
                    publish(
                        shell,
                        Action::DropFile {
                            point,
                            path: path.clone(),
                        },
                    );
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                if let Some(point) = content_in(cursor)
                    && self.state.is_editable()
                {
                    local.focused = true;
                    if let Some(text) = clipboard.read(clipboard::Kind::Primary)
                        && !text.is_empty()
                    {
                        publish(shell, Action::PastePrimary { point, text });
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if local.dragging => {
                local.drag_at = Some(*position);
                publish(shell, Action::Drag(relative(*position)));
                if edge_scroll(bounds, *position) != 0.0 {
                    shell.request_redraw();
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                // Tvar kurzoru nad odkazem bere odkazy jen z rozboru pro tuto revizi; po
                // úpravě je rozebere až pohyb myši (#228).
                if self.state.mode() == EditorMode::Reading || local.ctrl {
                    let _ = content_in(cursor).and_then(|point| self.state.link_at_point(point));
                }
                if let Some(delay) = self.state.preview_delay() {
                    let point = content_in(cursor);
                    let span = point.and_then(|point| self.state.link_at_point(point));
                    let same = match (&local.hover, &span) {
                        (Some(hover), Some(span)) => hover.chars == span.chars,
                        (None, None) => true,
                        _ => false,
                    };
                    if !same {
                        if local.hover.as_ref().is_some_and(|hover| hover.shown) {
                            publish(shell, Action::Hover(None));
                        }
                        local.hover = span.zip(point).map(|(span, point)| Hover {
                            chars: span.chars,
                            link: span.link,
                            point,
                            since: std::time::Instant::now(),
                            shown: false,
                        });
                        if local.hover.is_some() {
                            shell.request_redraw_at(std::time::Instant::now() + delay);
                        }
                    }
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta })
                if cursor.is_over(bounds) && local.ctrl && self.state.wheel_zoom() =>
            {
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / self.state.line_height(),
                };
                publish(shell, Action::Zoom(lines.signum()));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let line = self.state.line_height();
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (-x * line * 3.0, -y * line * 3.0),
                    mouse::ScrollDelta::Pixels { x, y } => (-x, -y),
                };
                // Při zalamování posouvá Shift+kolečko a vodorovný pohyb touchpadu jen tabulku
                // nebo blok kódu pod ukazatelem (ADR 0053), bez zalamování celý editor.
                let band_y = cursor
                    .position()
                    .map(|position| relative_to(bounds, position).y)
                    .filter(|y| self.state.wraps() && self.state.scroll_band_at(*y));
                let sideways = !self.state.wraps() || band_y.is_some();
                let (dx, dy) = if sideways && local.shift && dx == 0.0 {
                    (dy, 0.0)
                } else {
                    (dx, dy)
                };
                if let Some(y) = band_y {
                    if dx != 0.0 {
                        publish(shell, Action::ScrollBlock { y, pixels: dx });
                    }
                } else if !self.state.wraps() && dx != 0.0 {
                    publish(shell, Action::ScrollHorizontal(dx));
                }
                if dy != 0.0 {
                    publish(shell, Action::Scroll(dy));
                }
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                local.shift = modifiers.shift();
                local.ctrl = modifiers.control();
                if local.ctrl {
                    let _ = content_in(cursor).and_then(|point| self.state.link_at_point(point));
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modified_key,
                physical_key,
                modifiers,
                text,
                ..
            }) if local.focused => {
                local.shift = modifiers.shift();
                let key =
                    &crate::app::keys::shortcut_key(key, modified_key, physical_key, *modifiers);
                // Otevřená nabídka doplňování si bere navigační klávesy; app je zpracuje sama.
                if self.state.intercepts_keys()
                    && matches!(
                        key,
                        Key::Named(
                            Named::ArrowUp
                                | Named::ArrowDown
                                | Named::Enter
                                | Named::Tab
                                | Named::Escape
                        )
                    )
                    && !modifiers.control()
                    && !modifiers.alt()
                {
                    return;
                }
                if crate::app::keys::shortcut_of(key, *modifiers)
                    .is_some_and(|shortcut| self.keymap.action(&shortcut).is_some())
                {
                    return;
                }
                if let Some(action) =
                    key_action(key, *modifiers, text.as_deref(), |action| match action {
                        Shortcut::Copy => {
                            if let Some(selected) = self.state.selected_text() {
                                clipboard.write(clipboard::Kind::Standard, selected);
                            }
                            None
                        }
                        Shortcut::Cut => {
                            let selected = self.state.selected_text()?;
                            clipboard.write(clipboard::Kind::Standard, selected);
                            Some(Action::DeleteSelection)
                        }
                        // Bez textu ve schránce může být obrázek (uloží ho aplikace).
                        Shortcut::Paste => Some(
                            clipboard
                                .read(clipboard::Kind::Standard)
                                .map_or(Action::PasteImage, Action::Paste),
                        ),
                        Shortcut::PastePlain => clipboard
                            .read(clipboard::Kind::Standard)
                            .map(Action::Insert),
                    })
                {
                    publish(shell, action);
                    shell.capture_event();
                }
            }
            Event::InputMethod(event) if local.focused => match event {
                input_method::Event::Opened | input_method::Event::Closed => {
                    local.preedit = None;
                }
                input_method::Event::Preedit(content, selection) => {
                    local.preedit = (!content.is_empty()).then(|| Preedit {
                        content: content.clone(),
                        selection: selection.clone(),
                        text_size: Some(self.state.font_size().into()),
                    });
                }
                input_method::Event::Commit(text) => {
                    local.preedit = None;
                    for action in commit_actions(text) {
                        publish(shell, action);
                    }
                }
            },
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        // Bez zalamování je obsah posunutý doleva o vodorovný posun; posuvníky ne.
        let shift = self.state.horizontal_scroll();
        let origin = iced::Vector::new(bounds.x - shift, bounds.y);
        // Tabulky a bloky kódu posunuté každý zvlášť (ADR 0053): obdélníky se do nich přenesou.
        let bands = self.state.scroll_bands();
        let place = |rect: Rectangle| self.state.place(&bands, rect);
        // Rámeček bloku kódu sahá kousek vlevo od textu (UX-15); text se ořezává na `bounds`.
        let decor_bounds = Rectangle::new(
            Point::new(bounds.x - super::state::CODE_TEXT_PAD, bounds.y),
            Size::new(bounds.width + super::state::CODE_TEXT_PAD, bounds.height),
        );
        // Vrstva ořezává jen na své meze, ne na meze rodiče: editor částečně mimo viditelnou
        // část (výsledek bloku na ploše Domů pod okrajem rolování) se ořízne na `viewport`.
        let visible = |rect: Rectangle| {
            rect.intersection(viewport)
                .unwrap_or(Rectangle::new(rect.position(), Size::ZERO))
        };
        renderer.with_layer(visible(decor_bounds), |renderer| {
            let found: Vec<(Rectangle, bool)> = self
                .state
                .highlight_rects()
                .into_iter()
                .filter_map(|(rect, current)| Some((place(rect)?, current)))
                .collect();
            let fill_found = |renderer: &mut iced::Renderer, current: bool| {
                for (rect, _) in found.iter().filter(|(_, c)| *c == current) {
                    renderer.fill_quad(
                        Quad {
                            bounds: *rect + origin,
                            ..Quad::default()
                        },
                        Background::Color(if current {
                            self.colors.found_current
                        } else {
                            self.colors.found
                        }),
                    );
                }
            };
            fill_found(renderer, false);
            for (rect, color) in self
                .state
                .fill_rects()
                .into_iter()
                .filter_map(|(rect, color)| Some((place(rect)?, color)))
            {
                renderer.fill_quad(
                    Quad {
                        bounds: rect + origin,
                        border: iced::Border {
                            radius: 2.0.into(),
                            ..iced::Border::default()
                        },
                        ..Quad::default()
                    },
                    Background::Color(color),
                );
            }
            let mut selected: Vec<Rectangle> = self
                .state
                .selection_rects()
                .into_iter()
                .filter_map(place)
                .map(|rect| rect + origin)
                .collect();
            for rect in &selected {
                renderer.fill_quad(
                    Quad {
                        bounds: *rect,
                        ..Quad::default()
                    },
                    Background::Color(self.colors.selection),
                );
            }
            // Vybraný text má barvu čitelnou na podbarvení výběru: kreslí se z přebarvené kopie
            // sazby a původní text se pod ním vynechá. Aktuální shoda hledání má barvu vlastní.
            selected.retain(|rect| {
                !found.iter().any(|(match_, current)| {
                    let match_ = *match_ + origin;
                    *current
                        && match_.expand(1.0).intersection(rect).is_some_and(|common| {
                            common.width >= rect.width - 0.5 && common.height >= rect.height * 0.5
                        })
                })
            });
            let recolored = (!selected.is_empty())
                .then(|| self.state.selected_text_buffer(self.colors.selected_text));
            // Aktuální shoda je plná a nad výběrem (bývá vybraná), písmo v ní přebarví sazba.
            fill_found(renderer, true);
            // Text mimo posunuté pásy se kreslí s ořezem na úseky mezi nimi, každý posunutý pás
            // z téže sazby znovu, posunutý o svůj posun a oříznutý na sebe.
            // Text končí před posuvníkem, i když je řádek širší (UX-15).
            let text_bounds = Rectangle::new(bounds.position(), text_area(bounds.size()));
            let text = |renderer: &mut iced::Renderer, dx: f32, clip: Rectangle| {
                let Some(clip) = clip.intersection(&text_bounds) else {
                    return;
                };
                let position = Point::new(bounds.x - shift - dx, bounds.y);
                for clip_bounds in outside(clip, &selected) {
                    renderer.fill_raw(Raw {
                        buffer: self.state.raw_buffer(),
                        position,
                        color: self.colors.text,
                        clip_bounds,
                    });
                }
                let Some(recolored) = &recolored else {
                    return;
                };
                for clip_bounds in selected.iter().filter_map(|rect| clip.intersection(rect)) {
                    renderer.fill_raw(Raw {
                        buffer: recolored.clone(),
                        position,
                        color: self.colors.selected_text,
                        clip_bounds,
                    });
                }
            };
            let mut top = 0.0;
            for band in bands.iter().filter(|band| band.shift > 0.0) {
                text(
                    renderer,
                    0.0,
                    Rectangle::new(
                        Point::new(bounds.x, bounds.y + top),
                        Size::new(bounds.width, band.top - top),
                    ),
                );
                text(
                    renderer,
                    band.shift,
                    Rectangle::new(
                        Point::new(bounds.x + band.left, bounds.y + band.top),
                        Size::new(bounds.width - band.left, band.bottom - band.top),
                    ),
                );
                top = band.bottom;
            }
            text(
                renderer,
                0.0,
                Rectangle::new(
                    Point::new(bounds.x, bounds.y + top),
                    Size::new(bounds.width, (bounds.height - top).max(0.0)),
                ),
            );
            let offset = origin;
            // Dekorace po předělu `Decor::Layer` jdou do vlastní vrstvy: kreslí se až nad obrázky
            // (dlaždice mapy), které Iced jinak kreslí nad obdélníky téže vrstvy (#135).
            let mut parts: Vec<Vec<Decor>> = vec![Vec::new()];
            for decor in self
                .state
                .decorations()
                .into_iter()
                .filter_map(|decor| self.state.place_decor(&bands, decor))
            {
                match decor {
                    Decor::Layer => parts.push(Vec::new()),
                    decor => {
                        if let Some(part) = parts.last_mut() {
                            part.push(decor);
                        }
                    }
                }
            }
            let mut parts = parts.into_iter();
            for decor in parts.next().unwrap_or_default() {
                self.draw_decor(renderer, decor, bounds, offset);
            }
            for part in parts {
                renderer.with_layer(visible(bounds), |renderer| {
                    for decor in part {
                        self.draw_decor(renderer, decor, bounds, offset);
                    }
                });
            }
            for (rect, image) in self.state.image_rects() {
                renderer.draw_image(Image::new(image.handle), rect + origin, bounds);
            }
            for task in self.state.task_boxes() {
                draw_task(renderer, &self.colors, &task, origin, self.state.font());
            }
            // Kurzor svítí, jen když by se na jeho místo opravdu psalo.
            let cursors = if self.has_keyboard() {
                self.state.cursor_rects()
            } else {
                Vec::new()
            };
            for rect in cursors.into_iter().filter_map(place) {
                renderer.fill_quad(
                    Quad {
                        bounds: rect + origin,
                        ..Quad::default()
                    },
                    Background::Color(self.colors.cursor),
                );
            }
            // Pás, který se nevejde: tenký ukazatel polohy u spodního okraje.
            for band in &bands {
                let track = band.width.max(1.0);
                let visible = bounds.width - band.left;
                let length = (visible * visible / track).max(MIN_THUMB.min(visible));
                let start = band.left + band.shift / track * visible;
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle::new(
                            Point::new(bounds.x + start, bounds.y + band.bottom - BAND_THUMB),
                            Size::new(length.min(bounds.width - start), BAND_THUMB),
                        ),
                        border: iced::Border {
                            radius: (BAND_THUMB / 2.0).into(),
                            ..iced::Border::default()
                        },
                        ..Quad::default()
                    },
                    Background::Color(self.colors.border),
                );
            }
            if let Some((_, thumb)) = self.horizontal_scrollbar_rects(bounds) {
                renderer.fill_quad(
                    Quad {
                        bounds: thumb,
                        border: iced::Border {
                            radius: 3.0.into(),
                            ..iced::Border::default()
                        },
                        ..Quad::default()
                    },
                    Background::Color(self.colors.border),
                );
            }
            if let Some((track, thumb)) = self.scrollbar_rects(bounds) {
                let active = tree.state.downcast_ref::<Local>().thumb_grab.is_some()
                    || cursor.position().is_some_and(|p| track.contains(p));
                renderer.fill_quad(
                    Quad {
                        bounds: thumb,
                        border: iced::Border {
                            radius: 3.0.into(),
                            ..iced::Border::default()
                        },
                        ..Quad::default()
                    },
                    Background::Color(if active {
                        self.colors.muted
                    } else {
                        self.colors.border
                    }),
                );
            }
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        // Odkaz se otevírá prostým klikem v režimu čtení, jinak Ctrl+klikem.
        let follows_links =
            self.state.mode() == EditorMode::Reading || tree.state.downcast_ref::<Local>().ctrl;
        let over_task = cursor.position_in(layout.bounds()).is_some_and(|point| {
            let point = self.content(point);
            self.task_at(point).is_some()
                || self.fold_at(point).is_some()
                || self.copy_at(point).is_some()
                || self.toc_at(point).is_some()
                || self.query_task_at(point).is_some()
                || self.script_hit_at(point).is_some()
                || self.state.embed_link_at(point).is_some()
                || self.state.embed_task_at(point).is_some()
                || (follows_links && self.state.has_parsed_link_at_point(point))
        });
        let over_bar = self
            .scrollbar_rects(layout.bounds())
            .zip(cursor.position())
            .is_some_and(|((track, _), p)| track.contains(p));
        let over_hbar = self
            .horizontal_scrollbar_rects(layout.bounds())
            .zip(cursor.position())
            .is_some_and(|((track, _), p)| track.contains(p));
        let local = tree.state.downcast_ref::<Local>();
        if over_bar || over_hbar || local.thumb_grab.is_some() || local.hthumb_at.is_some() {
            mouse::Interaction::Idle
        } else if over_task {
            mouse::Interaction::Pointer
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
}

/// Zkratky, které potřebují schránku.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Shortcut {
    Copy,
    Cut,
    Paste,
    /// Ctrl+Shift+V: vložit text beze změny (bez převodu na tabulku).
    PastePlain,
}

/// Akce pro hotový text z IME. Nový řádek je `Newline` jako u klávesy Enter (pokračování seznamu)
/// a samotný tabulátor `Indent` jako klávesa Tab: softwarová klávesnice na Androidu posílá obě
/// klávesy jako text (ADR 0042).
fn commit_actions(text: &str) -> Vec<Action> {
    if text == "\t" {
        return vec![Action::Indent];
    }
    let mut actions = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            actions.push(Action::Newline);
        }
        if !line.is_empty() {
            actions.push(Action::Insert(line.to_owned()));
        }
    }
    actions
}

/// Co má stisk klávesy udělat s textem, když ho editoru předává jiná část okna.
#[derive(Debug)]
pub(crate) enum KeyEdit {
    Action(Action),
    Clipboard(Shortcut),
}

/// Úprava, kterou by stisk klávesy udělal v editoru; psaní znaků sem nepatří.
pub(crate) fn key_edit(key: &Key, modifiers: keyboard::Modifiers) -> Option<KeyEdit> {
    let mut clipboard = None;
    let action = key_action(key, modifiers, None, |shortcut| {
        clipboard = Some(shortcut);
        None
    });
    action
        .map(KeyEdit::Action)
        .or(clipboard.map(KeyEdit::Clipboard))
}

/// Akce pro napsaný text.
pub(crate) fn typed(text: &str) -> Action {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Action::Type(c),
        _ => Action::Insert(text.into()),
    }
}

/// Převede stisk klávesy na akci; `clipboard` obslouží zkratky se schránkou.
fn key_action(
    key: &Key,
    modifiers: keyboard::Modifiers,
    text: Option<&str>,
    mut clipboard: impl FnMut(Shortcut) -> Option<Action>,
) -> Option<Action> {
    let shift = modifiers.shift();
    let ctrl = modifiers.control();

    if let Key::Named(named) = key {
        // Alt+šipky patří historii zpět a vpřed (viz `app::keys`).
        if modifiers.alt() && matches!(named, Named::ArrowLeft | Named::ArrowRight) {
            return None;
        }
        let motion = |plain: Motion, with_ctrl: Motion| {
            Some(Action::Move(if ctrl { with_ctrl } else { plain }, shift))
        };
        return match named {
            Named::ArrowLeft => motion(Motion::Left, Motion::WordLeft),
            Named::ArrowRight => motion(Motion::Right, Motion::WordRight),
            Named::ArrowUp if ctrl && modifiers.alt() => Some(Action::AddCursorVertical(-1)),
            Named::ArrowDown if ctrl && modifiers.alt() => Some(Action::AddCursorVertical(1)),
            Named::ArrowUp => Some(Action::Move(Motion::Up, shift)),
            Named::ArrowDown => Some(Action::Move(Motion::Down, shift)),
            Named::Home => motion(Motion::LineStart, Motion::DocStart),
            Named::End => motion(Motion::LineEnd, Motion::DocEnd),
            Named::PageUp => Some(Action::Move(Motion::PageUp, shift)),
            Named::PageDown => Some(Action::Move(Motion::PageDown, shift)),
            Named::Backspace if ctrl => Some(Action::DeleteWordBackward),
            Named::Backspace => Some(Action::Backspace),
            Named::Delete if ctrl => Some(Action::DeleteWordForward),
            Named::Delete if shift => clipboard(Shortcut::Cut),
            Named::Delete => Some(Action::Delete),
            Named::Insert if ctrl => clipboard(Shortcut::Copy),
            Named::Insert if shift => clipboard(Shortcut::Paste),
            Named::Enter => Some(Action::Newline),
            Named::Tab if !ctrl && shift => Some(Action::Outdent),
            Named::Tab if !ctrl => Some(Action::Indent),
            // Mezerník je v Icedu pojmenovaná klávesa, ne znak.
            Named::Space if !modifiers.command() => Some(Action::Insert(" ".into())),
            _ => None,
        };
    }

    // Alt+Shift+1–4 a Alt+Shift+- nejsou psaní: dřívější výchozí zkratky zvýraznění, které může
    // mít uživatel v `[keys]` (Alt+Shift na Linuxu přepíná rozložení, proto jsou teď Ctrl+Alt).
    if modifiers.alt()
        && modifiers.shift()
        && matches!(key, Key::Character(c) if matches!(c.as_str(), "1" | "2" | "3" | "4" | "-"))
    {
        return None;
    }

    if modifiers.command() {
        let Key::Character(character) = key else {
            return None;
        };
        return match character.to_lowercase().as_str() {
            "a" => Some(Action::SelectAll),
            "c" => clipboard(Shortcut::Copy),
            "x" => clipboard(Shortcut::Cut),
            "v" if shift => clipboard(Shortcut::PastePlain),
            "v" => clipboard(Shortcut::Paste),
            "z" if shift => Some(Action::Redo),
            "z" => Some(Action::Undo),
            "y" => Some(Action::Redo),
            // Ctrl+D (další výskyt) a Ctrl+K (blok kódu) jsou v mapě kláves (`app::keys`).
            _ => None,
        };
    }

    let text = text?;
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    // Alt+písmeno je zkratka, ne psaní. AltGr (české @, €) dává jiný znak než klávesa a projde.
    if modifiers.alt()
        && !modifiers.control()
        && let Key::Character(character) = key
        && text.to_lowercase() == character.to_lowercase()
    {
        return None;
    }
    Some(typed(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: keyboard::Modifiers, text: Option<&str>) -> Option<Action> {
        key_action(&key, modifiers, text, |_| Some(Action::SelectAll))
    }

    fn inserted(action: Option<Action>) -> Option<String> {
        match action {
            Some(Action::Insert(text)) => Some(text),
            Some(Action::Type(c)) => Some(c.to_string()),
            _ => None,
        }
    }

    #[test]
    fn text_outside_the_selection_covers_the_rest_of_the_view_once() {
        let rect = |x, y, w, h| Rectangle::new(Point::new(x, y), Size::new(w, h));
        let view = rect(0.0, 0.0, 100.0, 60.0);
        assert_eq!(outside(view, &[]), [view]);
        assert_eq!(outside(view, &[rect(200.0, 0.0, 10.0, 10.0)]), [view]);
        assert!(outside(view, &[view]).is_empty());
        let holes = [rect(40.0, 0.0, 60.0, 20.0), rect(0.0, 20.0, 30.0, 20.0)];
        let parts = outside(view, &holes);
        let area = |r: &Rectangle| r.width * r.height;
        let total: f32 = parts.iter().chain(&holes).map(area).sum();
        assert_eq!(total, area(&view));
        for (index, part) in parts.iter().enumerate() {
            let others = parts[index + 1..].iter().chain(&holes);
            assert!(
                others
                    .clone()
                    .all(|other| part.intersection(other).is_none())
            );
        }
    }

    #[test]
    fn space_inserts_a_space() {
        let action = press(
            Key::Named(Named::Space),
            keyboard::Modifiers::empty(),
            Some(" "),
        );
        assert_eq!(inserted(action).as_deref(), Some(" "));

        let shifted = press(
            Key::Named(Named::Space),
            keyboard::Modifiers::SHIFT,
            Some(" "),
        );
        assert_eq!(inserted(shifted).as_deref(), Some(" "));
    }

    #[test]
    fn ctrl_space_does_not_insert() {
        let action = press(
            Key::Named(Named::Space),
            keyboard::Modifiers::CTRL,
            Some(" "),
        );
        assert!(inserted(action).is_none());
    }

    #[test]
    fn characters_insert_their_text() {
        // Česká klávesa „2“ v rozložení cz (qwerty) a znak složený mrtvou klávesou.
        for text in ["ě", "ó", "Ť"] {
            let action = press(
                Key::Character(text.into()),
                keyboard::Modifiers::empty(),
                Some(text),
            );
            assert_eq!(inserted(action).as_deref(), Some(text));
        }
    }

    #[test]
    fn newline_and_tab_from_input_method_act_like_keys() {
        let actions = commit_actions("\n");
        assert!(matches!(actions.as_slice(), [Action::Newline]));

        let actions = commit_actions("slovo\ndalší");
        assert!(matches!(
            actions.as_slice(),
            [Action::Insert(a), Action::Newline, Action::Insert(b)] if a == "slovo" && b == "další"
        ));

        let actions = commit_actions("\t");
        assert!(matches!(actions.as_slice(), [Action::Indent]));

        let actions = commit_actions("ž");
        assert!(matches!(actions.as_slice(), [Action::Insert(text)] if text == "ž"));
    }

    #[test]
    fn dead_key_alone_inserts_nothing() {
        // Samotná mrtvá klávesa nemá text, znak přijde až s další klávesou.
        let action = press(Key::Unidentified, keyboard::Modifiers::empty(), None);
        assert!(action.is_none());
    }

    #[test]
    fn enter_is_a_newline_action_not_carriage_return() {
        let action = press(
            Key::Named(Named::Enter),
            keyboard::Modifiers::empty(),
            Some("\r"),
        );
        assert!(matches!(action, Some(Action::Newline)));
    }

    #[test]
    fn multi_cursor_shortcuts() {
        let ctrl_alt = keyboard::Modifiers::CTRL | keyboard::Modifiers::ALT;
        let up = press(Key::Named(Named::ArrowUp), ctrl_alt, None);
        assert!(matches!(up, Some(Action::AddCursorVertical(-1))));
        let down = press(Key::Named(Named::ArrowDown), ctrl_alt, None);
        assert!(matches!(down, Some(Action::AddCursorVertical(1))));
        let plain = press(
            Key::Named(Named::ArrowUp),
            keyboard::Modifiers::empty(),
            None,
        );
        assert!(matches!(plain, Some(Action::Move(Motion::Up, false))));
        // Ctrl+D je v mapě kláves (`app::keys`), widget ho nezpracuje.
        let next = press(
            Key::Character("d".into()),
            keyboard::Modifiers::CTRL,
            Some("d"),
        );
        assert!(next.is_none());
        // Alt+písmeno nevkládá znak, AltGr (jiný znak než klávesa) ano.
        let alt = press(
            Key::Character("x".into()),
            keyboard::Modifiers::ALT,
            Some("x"),
        );
        assert!(alt.is_none());
        let altgr = press(
            Key::Character("v".into()),
            keyboard::Modifiers::ALT,
            Some("@"),
        );
        assert!(inserted(altgr).as_deref() == Some("@"));
    }

    #[test]
    fn tab_indents_and_shift_tab_outdents() {
        let tab = || Key::Named(Named::Tab);
        let action = press(tab(), keyboard::Modifiers::empty(), Some("\t"));
        assert!(matches!(action, Some(Action::Indent)));
        let action = press(tab(), keyboard::Modifiers::SHIFT, None);
        assert!(matches!(action, Some(Action::Outdent)));
        assert!(press(tab(), keyboard::Modifiers::CTRL, None).is_none());
    }

    #[test]
    fn a_typed_character_is_a_type_action_and_longer_text_an_insert() {
        let typed = press(
            Key::Character("a".into()),
            keyboard::Modifiers::empty(),
            Some("a"),
        );
        assert!(matches!(typed, Some(Action::Type('a'))));
        let composed = press(
            Key::Character("a".into()),
            keyboard::Modifiers::empty(),
            Some("ab"),
        );
        assert!(matches!(composed, Some(Action::Insert(_))));
    }

    #[test]
    fn shortcuts_do_not_insert_text() {
        let action = press(
            Key::Character("c".into()),
            keyboard::Modifiers::CTRL,
            Some("c"),
        );
        assert!(inserted(action).is_none());
    }
}
