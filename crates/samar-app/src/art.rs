//! Ilustrace skinu tématu (issue #303, doplněk ADR 0057): průhledné PNG v běžné
//! a dvojnásobné hustotě (`assets/art/<sada>/`), vložené do binárky.
//!
//! Ilustrace je jen ve volném místě: prvek [`spare`] dostane zbytek plochy, který obsahu
//! zůstal, a obrázek ukáže, jen když se do něj celý vejde. Obsahu tedy nikdy neubere místo
//! a v malém okně nebo pod dlouhým stromem zmizí. Pod text poznámky se nedává nikdy.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{self, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Space, container, image, responsive};
use iced::{Element, Event, Length, Rectangle, Size, Vector, mouse, window};
use samar_theme::{ArtSlot, Illustrations};

use crate::app::Message;

/// PNG ilustrací: název (jak ho uvádí `Illustrations::file`), běžná a dvojnásobná hustota.
const FILES: [(&str, &[u8], &[u8]); 6] = [
    (
        "talir",
        include_bytes!("../assets/art/ufo/talir.png"),
        include_bytes!("../assets/art/ufo/talir@2x.png"),
    ),
    (
        "talir-maly",
        include_bytes!("../assets/art/ufo/talir-maly.png"),
        include_bytes!("../assets/art/ufo/talir-maly@2x.png"),
    ),
    (
        "lupa",
        include_bytes!("../assets/art/ufo/lupa.png"),
        include_bytes!("../assets/art/ufo/lupa@2x.png"),
    ),
    (
        "kos",
        include_bytes!("../assets/art/ufo/kos.png"),
        include_bytes!("../assets/art/ufo/kos@2x.png"),
    ),
    (
        "krajina-panel",
        include_bytes!("../assets/art/ufo/krajina-panel.png"),
        include_bytes!("../assets/art/ufo/krajina-panel@2x.png"),
    ),
    (
        "krajina-pas",
        include_bytes!("../assets/art/ufo/krajina-pas.png"),
        include_bytes!("../assets/art/ufo/krajina-pas@2x.png"),
    ),
];

/// Rozbalený obrázek: rozměr v pixelech a předaný rendereru.
#[derive(Debug, Clone)]
struct Decoded {
    width: u32,
    height: u32,
    handle: image::Handle,
}

/// Obrázky se rozbalí až při prvním použití (téma bez ilustrací je nikdy nerozbalí).
static DECODED: [OnceLock<Option<Decoded>>; 12] = [const { OnceLock::new() }; 12];

fn decode(bytes: &[u8]) -> Option<Decoded> {
    let picture = ::image::load_from_memory_with_format(bytes, ::image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (width, height) = picture.dimensions();
    Some(Decoded {
        width,
        height,
        handle: image::Handle::from_rgba(width, height, picture.into_raw()),
    })
}

/// Obrázek `index` z [`FILES`] v hustotě `double` (dvojnásobná) nebo běžné.
fn picture(index: usize, double: bool) -> Option<&'static Decoded> {
    let (_, normal, retina) = FILES.get(index)?;
    let slot = DECODED.get(index * 2 + usize::from(double))?;
    slot.get_or_init(|| decode(if double { retina } else { normal }))
        .as_ref()
}

/// Jak velká ilustrace je.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Fit {
    /// Přirozená velikost (rozměr obrázku v běžné hustotě) krát daný poměr.
    Natural(f32),
    /// Na celou dostupnou šířku (poměr stran zůstane), nejvýš `max` pixelů.
    Width { max: f32 },
}

/// Ilustrace pro místo `slot`, připravená k vykreslení.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Art {
    index: usize,
    /// Rozměr v běžné hustotě = velikost v logických pixelech při poměru 1.
    natural: Size,
}

impl Art {
    /// Ilustrace sady `set` pro místo `slot`; `None`, když ji téma nemá.
    pub(crate) fn of(set: Illustrations, slot: ArtSlot) -> Option<Self> {
        let name = set.file(slot)?;
        let index = FILES.iter().position(|(n, ..)| *n == name)?;
        let base = picture(index, false)?;
        Some(Self {
            index,
            natural: Size::new(base.width as f32, base.height as f32),
        })
    }

    /// Výška obrázku v logických pixelech při poměru 1.
    pub(crate) fn natural_height(self) -> f32 {
        self.natural.height.max(1.0)
    }

    /// Velikost obrázku pro dostupnou šířku `width`.
    fn size(self, fit: Fit, width: f32) -> Size {
        let ratio = self.natural.height / self.natural.width.max(1.0);
        match fit {
            Fit::Natural(factor) => {
                Size::new(self.natural.width * factor, self.natural.height * factor)
            }
            Fit::Width { max } => {
                let width = width.min(max);
                Size::new(width, width * ratio)
            }
        }
    }

    /// Obrázek pro zobrazení o šířce `width` při měřítku okna `scale`: běžná hustota, pokud
    /// stačí, jinak dvojnásobná.
    fn handle(self, width: f32, scale: f32) -> Option<image::Handle> {
        let double = width * scale > self.natural.width + 0.5;
        picture(self.index, double)
            .or_else(|| picture(self.index, false))
            .map(|decoded| decoded.handle.clone())
    }
}

/// Které ilustrace se do místa `room` vejdou: nejdřív dolní, nad ní do zbytku horní.
fn arrange(room: Size, top: Option<Size>, bottom: Option<Size>) -> (Option<Size>, Option<Size>) {
    let bottom = bottom.filter(|size| fits(*size, room));
    let left = Size::new(
        room.width,
        room.height - bottom.map_or(0.0, |size| size.height),
    );
    (top.filter(|size| fits(*size, left)), bottom)
}

/// Vejde se obrázek o velikosti `art` do místa `room` (s půlpixelovou tolerancí)?
fn fits(art: Size, room: Size) -> bool {
    art.width > 1.0 && art.width <= room.width + 0.5 && art.height <= room.height + 0.5
}

/// Ilustrace v jednom volném místě: obrázek, velikost a vodorovné zarovnání.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placed {
    pub art: Art,
    pub fit: Fit,
    pub align: Horizontal,
    /// Obrázek se vznáší (efekt `float`): počátek času pohybu; `None` = stojí.
    pub float: Option<Instant>,
}

impl Placed {
    /// Místo, které obrázek potřebuje: při vznášení navíc rozkmit nahoru i dolů.
    fn room(self, width: f32) -> Size {
        let size = self.art.size(self.fit, width);
        match self.float {
            Some(_) => Size::new(size.width, size.height + 2.0 * FLOAT_AMPLITUDE),
            None => size,
        }
    }
}

/// O kolik pixelů se vznášející se obrázek pohne nahoru a dolů.
pub(crate) const FLOAT_AMPLITUDE: f32 = 3.0;
/// Perioda vznášení.
const FLOAT_PERIOD: Duration = Duration::from_millis(4200);
/// Odstup snímků vznášení: pár pixelů za sekundy nepotřebuje plnou snímkovou frekvenci.
const FLOAT_STEP: Duration = Duration::from_millis(66);

/// Posun vznášejícího se obrázku v čase `now` (0 až dvojnásobek rozkmitu, začíná uprostřed).
fn float_offset(epoch: Instant, now: Instant) -> f32 {
    let phase = now.saturating_duration_since(epoch).as_secs_f32() / FLOAT_PERIOD.as_secs_f32();
    FLOAT_AMPLITUDE * (1.0 + (phase * std::f32::consts::TAU).sin())
}

/// Obrázek, který se pomalu vznáší nahoru a dolů v rezervě `2 × FLOAT_AMPLITUDE` nad svou
/// výškou. Další snímek si řekne jen tehdy, když je vidět (je ve viditelné části okna);
/// pohled se kvůli pohybu znovu nesestavuje.
struct Hover<'a> {
    content: Element<'a, Message>,
    epoch: Instant,
}

impl Widget<Message, iced::Theme, iced::Renderer> for Hover<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = child.size();
        layout::Node::with_children(
            Size::new(size.width, size.height + 2.0 * FLOAT_AMPLITUDE),
            vec![child],
        )
    }

    fn update(
        &mut self,
        _tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && layout.bounds().intersects(viewport)
        {
            shell.request_redraw_at(*now + FLOAT_STEP);
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child) = layout.children().next() else {
            return;
        };
        let offset = Vector::new(0.0, float_offset(self.epoch, Instant::now()));
        renderer.with_translation(offset, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child,
                cursor,
                viewport,
            );
        });
    }
}

/// Obrázek `placed` ve velikosti `size` zarovnaný v ploše o výšce `height`.
fn draw<'a>(
    placed: Placed,
    size: Size,
    height: f32,
    top: bool,
    scale: f32,
) -> Element<'a, Message> {
    let Some(handle) = placed.art.handle(size.width, scale) else {
        return Space::new().height(Length::Fixed(height)).into();
    };
    let picture = image(handle)
        .width(Length::Fixed(size.width))
        .height(Length::Fixed(size.height));
    let picture: Element<'a, Message> = match placed.float {
        Some(epoch) => Element::new(Hover {
            content: picture.into(),
            epoch,
        }),
        None => picture.into(),
    };
    container(picture)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .align_x(placed.align)
        .align_y(if top { Vertical::Top } else { Vertical::Bottom })
        .into()
}

/// Volné místo s ilustracemi: prvek vyplní, co mu rodič nechá (`Length::Fill`), dole ukáže
/// `bottom` a nad ním nahoře `top`, každou jen když se do zbylého místa celá vejde (dolní má
/// přednost). Bez ilustrací (jiné téma) je to prázdný prvek nulové velikosti, rozložení se
/// nemění.
pub(crate) fn spare<'a>(
    top: Option<Placed>,
    bottom: Option<Placed>,
    scale: f32,
) -> Element<'a, Message> {
    if top.is_none() && bottom.is_none() {
        return Space::new().into();
    }
    responsive(move |room| {
        let (top_room, bottom_room) = arrange(
            room,
            top.map(|placed| placed.room(room.width)),
            bottom.map(|placed| placed.room(room.width)),
        );
        let left = room.height - bottom_room.map_or(0.0, |size| size.height);
        // Vejde-li se obrázek i s rozkmitem vznášení, kreslí se ve své velikosti.
        let top = top
            .filter(|_| top_room.is_some())
            .map(|placed| (placed, placed.art.size(placed.fit, room.width)));
        let bottom = bottom
            .filter(|_| bottom_room.is_some())
            .map(|placed| (placed, placed.art.size(placed.fit, room.width)));
        let mut column = iced::widget::column![];
        if let Some((placed, size)) = top {
            column = column.push(draw(placed, size, left, true, scale));
        } else {
            column = column.push(Space::new().height(Length::Fixed(left.max(0.0))));
        }
        if let Some((placed, size)) = bottom {
            let height = bottom_room.map_or(size.height, |room| room.height);
            column = column.push(draw(placed, size, height, false, scale));
        }
        column.width(Length::Fill).height(Length::Fill).into()
    })
    .into()
}

/// Ilustrace pevné velikosti `fit` (nezávisle na rodiči), jen když okno má aspoň `room`
/// místa. Pro prázdné stavy v plovoucích oknech (hledání), kde rodič volné místo neurčuje.
pub(crate) fn sized<'a>(
    art: Option<Art>,
    factor: f32,
    room: Size,
    scale: f32,
) -> Option<Element<'a, Message>> {
    let art = art?;
    let size = art.size(Fit::Natural(factor), f32::INFINITY);
    if !fits(size, room) {
        return None;
    }
    let handle = art.handle(size.width, scale)?;
    Some(
        image(handle)
            .width(Length::Fixed(size.width))
            .height(Length::Fixed(size.height))
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ufo_slot_has_both_densities() {
        for slot in ArtSlot::ALL {
            let art = Art::of(Illustrations::Ufo, slot).unwrap();
            let normal = picture(art.index, false).unwrap();
            let double = picture(art.index, true).unwrap();
            assert_eq!(double.width, normal.width * 2, "{slot:?}");
            assert!(double.height.abs_diff(normal.height * 2) <= 1, "{slot:?}");
            // Průhledné pozadí: levý horní roh je průhledný.
            let (_, bytes, _) = FILES[art.index];
            let rgba = ::image::load_from_memory(bytes).unwrap().into_rgba8();
            assert_eq!(rgba.get_pixel(0, 0)[3], 0, "{slot:?}");
        }
        assert!(Art::of(Illustrations::None, ArtSlot::EmptyHome).is_none());
    }

    #[test]
    fn art_shows_only_when_it_fits_the_spare_room() {
        let art = Art::of(Illustrations::Ufo, ArtSlot::PanelBottom).unwrap();
        let size = art.size(Fit::Width { max: 400.0 }, 240.0);
        assert!((size.width - 240.0).abs() < 1e-3);
        assert!(fits(size, Size::new(240.0, size.height)));
        assert!(!fits(size, Size::new(240.0, size.height - 2.0)));
        assert!(!fits(size, Size::new(0.0, 0.0)));
        let badge = Art::of(Illustrations::Ufo, ArtSlot::HomeBadge).unwrap();
        assert!(sized(Some(badge), 1.0, Size::new(10.0, 10.0), 1.0).is_none());
        assert!(sized(Some(badge), 1.0, Size::new(500.0, 500.0), 1.0).is_some());
        assert!(sized(None, 1.0, Size::new(500.0, 500.0), 1.0).is_none());
    }

    #[test]
    fn the_bottom_art_wins_and_the_top_one_takes_what_is_left() {
        let room = Size::new(800.0, 500.0);
        let horizon = Size::new(800.0, 90.0);
        let saucer = Size::new(200.0, 320.0);
        assert_eq!(
            arrange(room, Some(saucer), Some(horizon)),
            (Some(saucer), Some(horizon))
        );
        // Málo místa: talíř zmizí, obzor zůstane; ještě méně: nic.
        let low = Size::new(800.0, 300.0);
        assert_eq!(
            arrange(low, Some(saucer), Some(horizon)),
            (None, Some(horizon))
        );
        let tiny = Size::new(800.0, 40.0);
        assert_eq!(arrange(tiny, Some(saucer), Some(horizon)), (None, None));
        // Úzké místo: obrázek se nezmenšuje ani neořezává, zmizí.
        let narrow = Size::new(150.0, 900.0);
        assert_eq!(arrange(narrow, Some(saucer), None), (None, None));
    }

    #[test]
    fn a_floating_picture_needs_room_for_its_swing_and_stays_in_it() {
        let art = Art::of(Illustrations::Ufo, ArtSlot::EmptyHome).unwrap();
        let still = Placed {
            art,
            fit: Fit::Natural(1.0),
            align: Horizontal::Center,
            float: None,
        };
        let floating = Placed {
            float: Some(Instant::now()),
            ..still
        };
        let size = art.size(Fit::Natural(1.0), f32::INFINITY);
        assert_eq!(still.room(1000.0), size);
        assert_eq!(
            floating.room(1000.0).height,
            size.height + 2.0 * FLOAT_AMPLITUDE
        );
        // Místo přesně na obrázek: stojící se vejde, vznášející se ne (neořízne se).
        let exact = Size::new(1000.0, size.height);
        assert!(arrange(exact, Some(still.room(1000.0)), None).0.is_some());
        assert!(
            arrange(exact, Some(floating.room(1000.0)), None)
                .0
                .is_none()
        );
        let epoch = Instant::now();
        for step in 0..80 {
            let offset = float_offset(epoch, epoch + FLOAT_STEP * step);
            assert!((0.0..=2.0 * FLOAT_AMPLITUDE).contains(&offset), "{offset}");
        }
        assert!((float_offset(epoch, epoch) - FLOAT_AMPLITUDE).abs() < 1e-4);
    }

    #[test]
    fn the_double_density_is_used_on_hidpi_or_when_stretched() {
        let art = Art::of(Illustrations::Ufo, ArtSlot::EmptyTrash).unwrap();
        let normal = picture(art.index, false).unwrap().handle.clone();
        let double = picture(art.index, true).unwrap().handle.clone();
        let width = art.natural.width;
        assert_eq!(art.handle(width, 1.0).unwrap().id(), normal.id());
        assert_eq!(art.handle(width, 2.0).unwrap().id(), double.id());
        assert_eq!(art.handle(width * 1.5, 1.0).unwrap().id(), double.id());
    }
}
