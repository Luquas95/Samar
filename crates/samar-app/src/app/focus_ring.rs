//! Ovládání okna Nastavení klávesnicí: kruh fokusu.
//!
//! Tlačítka, přepínače ani rozbalovací nabídky Icedu klávesnici neumějí. Každý ovládací prvek
//! Nastavení je proto zabalený do zastávky [`Stop`] (nabídka je sama zastávkou, [`Select`]), která
//! se hlásí jako prvek s fokusem stejně jako textové pole, a když ho má, kreslí kolem sebe
//! rámeček.
//!
//! - **Seznam zastávek** se nikde nevypisuje ručně: je to pořadí, v jakém [`DialogFocus`] potká
//!   zastávky a pole ve vykresleném dialogu. Nový prvek stačí obalit přes [`Samar::stop`].
//! - **Stav okna** ([`Ring`]) si pamatuje, která zastávka fokus má, a poslední pořadí. Když
//!   prvek po překreslení zmizí nebo se posune, fokus se vrátí na něj, jinak na nejbližší další.
//! - **Zašedlý prvek** Tab přeskočí, ale fokus mu zůstane i po překreslení, ať během čekání
//!   (ověření připojení) neuteče na cizí tlačítko. Stejně se chová neaktivní oddíl navigace.
//! - **Rámeček** se kreslí, jen když se okno ovládá klávesnicí: klik fokus přesune, rámeček ukáže
//!   až první klávesa.
//! - **Klávesy:** Tab vyřizuje aplikace (`settings_tab`), mezerník, Enter a šipky vlevo a vpravo
//!   zastávka sama. Šipky nahoru a dolů na stránce hlídá [`Arrows`], ať nepřepínají oddíly.

use std::cell::Cell;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::operation::{
    Focusable, Operation, Outcome, Scrollable, TextInput, scrollable::AbsoluteOffset,
};
use iced::advanced::widget::{self, Id, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::overlay::menu;
use iced::widget::pick_list;
use iced::{
    Border, Color, Element, Event, Font, Length, Padding, Pixels, Point, Rectangle, Size, Task,
    Vector, mouse, touch,
};

use super::importer::ImportMessage;
use super::meta_edit::MetaEditMessage;
use super::scripts::ScriptMessage;
use super::settings::{SettingsMessage, dialog_id, settings_body_id};
use super::sidebar::{ellipsize_middle, ellipsize_rows, text_width};
use super::task_dialog::DialogMessage;
use super::templates::TemplateMessage;
use super::{Message, Prompt, Samar};
use crate::style;

/// Tloušťka rámečku fokusu a jeho odstup od prvku.
const RING_WIDTH: f32 = 2.0;
const RING_GAP: f32 = 2.0;
/// Místo, které po odrolování zůstane nad a pod prvkem s fokusem.
const REVEAL_MARGIN: f32 = 24.0;

/// Id zastávky: druh prvku a čeho se týká (klíč volby, modul, vault).
pub(super) fn stop_id(kind: &str, key: impl std::fmt::Display) -> Id {
    Id::from(format!("settings-stop-{kind}-{key}"))
}

/// Id dialogu nad Nastavením (potvrzovací dotaz).
pub(crate) fn prompt_dialog_id() -> Id {
    Id::new("settings-prompt")
}

/// Zastávka dotazu, která pošle `message`.
pub(crate) fn prompt_stop_id(message: &Message) -> Id {
    Id::from(format!("settings-prompt-{message:?}"))
}

/// Kruh fokusu ve stavu okna Nastavení.
#[derive(Debug, Default)]
pub(super) struct Ring {
    /// Zastávka, která má fokus; `None` = nic, nebo textové pole (to si ho drží samo).
    pub(super) at: Option<Id>,
    /// Pořadí prvků při posledním průchodu dialogem.
    pub(super) order: Vec<Id>,
    /// Prvek, kterému se má fokus dát po překreslení.
    pub(super) next: Option<Id>,
    /// Není-li prvek `next`, dostane fokus první prvek stránky (skok z hledání).
    pub(super) enter: bool,
    /// Okno se změnilo: ověřit, že prvek s fokusem ještě existuje.
    pub(super) check: bool,
    /// Nad oknem je dotaz a prvky pod ním už fokus ztratily.
    pub(super) covered: bool,
    /// Naposled se klikalo myší: přesun fokusu rámeček neukáže.
    pub(super) quiet: bool,
}

impl Ring {
    /// Drží fokus zastávka, takže se okno ovládá klávesnicí, přejde po překreslení na `id`.
    pub(super) fn follow(&mut self, id: Id) {
        if self.at.is_some() {
            self.next = Some(id);
        }
    }
}

/// Kde je fokus a jaké prvky dialog má; hlásí ho [`DialogFocus`] po přesunu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FocusReport {
    /// Zastávka s fokusem; `None` = fokus má textové pole.
    pub(super) at: Option<Id>,
    pub(super) order: Vec<Id>,
    /// Hlásí dotaz, ne okno Nastavení.
    prompt: bool,
}

impl From<FocusReport> for Message {
    fn from(report: FocusReport) -> Self {
        if report.prompt {
            return Self::PromptFocused(report.at);
        }
        Self::Settings(SettingsMessage::RingMoved(report))
    }
}

/// Testy pouštějí operace bez výsledku.
#[cfg(test)]
impl From<FocusReport> for () {
    fn from(_report: FocusReport) {}
}

/// Klávesy bez Ctrl, Alt a Super; ty patří zkratkám aplikace.
pub(super) fn plain(modifiers: Modifiers) -> bool {
    !(modifiers.control() || modifiers.alt() || modifiers.logo())
}

/// Mezerník nebo Enter.
pub(super) fn activates(key: &Key) -> bool {
    match key {
        Key::Named(Named::Enter | Named::Space) => true,
        Key::Character(text) => text.as_str() == " ",
        _ => false,
    }
}

/// Samotný Shift, Ctrl, Alt nebo Super ještě není ovládání klávesnicí.
fn is_modifier(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            Named::Shift
                | Named::Control
                | Named::Alt
                | Named::AltGraph
                | Named::Super
                | Named::Meta
        )
    )
}

/// Stisk levého tlačítka nebo prstu.
fn pressed(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
    )
}

/// Značka v operacích: hned za ní se hlásí zastávka, ne textové pole.
struct StopMark {
    /// Zastaví se na ní Tab? (Ne na zašedlé.)
    step: bool,
    /// Tab na ni dojde až za následujícím prvkem.
    late: bool,
    /// Vyplní operace: fokus dostává bez rámečku.
    quiet: bool,
}

/// Kdy se na zastávce zastaví Tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Yes,
    Skip,
    /// Až za prvkem, který je v okně hned po ní.
    Late,
}

impl Step {
    fn when(on: bool) -> Self {
        if on { Self::Yes } else { Self::Skip }
    }
}

/// Fokus zastávky; id hlídá, že po překreslení nepřejde na jiný prvek na stejném místě.
#[derive(Debug)]
struct Focus {
    id: Id,
    focused: bool,
    /// Kreslí se rámeček? Po kliku myší až od první klávesy.
    visible: bool,
}

impl Focus {
    fn new(id: &Id) -> Self {
        Self {
            id: id.clone(),
            focused: false,
            visible: false,
        }
    }

    /// Ohlásí se operaci jako zastávka. Tichá operace (po kliku myší) rámeček neukáže, ani když
    /// prvek fokus už má; rámeček, který vidět byl, zůstane.
    fn report(&mut self, step: Step, bounds: Rectangle, operation: &mut dyn Operation) {
        let id = self.id.clone();
        let shown = self.focused && self.visible;
        let mut mark = StopMark {
            step: step != Step::Skip,
            late: step == Step::Late,
            quiet: false,
        };
        operation.custom(Some(&id), bounds, &mut mark);
        operation.focusable(Some(&id), bounds, self);
        if mark.quiet {
            self.visible = self.focused && shown;
        }
    }

    /// Klávesa stisknutá s fokusem ukáže rámeček.
    fn show(&mut self, key: &Key, tracked: bool, shell: &mut Shell<'_, Message>) {
        if self.visible || is_modifier(key) {
            return;
        }
        self.visible = true;
        shell.request_redraw();
        if tracked {
            shell.publish(Message::Settings(SettingsMessage::RingShown));
        }
    }

    /// Převezme id prvku; `true` = na tomto místě je jiný prvek než dřív.
    fn retarget(&mut self, id: &Id) -> bool {
        if self.id == *id {
            return false;
        }
        *self = Self::new(id);
        true
    }

    /// Klik fokus dá (`over`), klik jinam vezme; okno se o tom dozví.
    fn press(&mut self, over: bool, tracked: bool, shell: &mut Shell<'_, Message>) {
        if self.visible {
            self.visible = false;
            shell.request_redraw();
        }
        if self.focused == over {
            return;
        }
        self.focused = over;
        shell.request_redraw();
        if tracked {
            shell.publish(Message::Settings(SettingsMessage::RingPressed(
                self.id.clone(),
                over,
            )));
        }
    }
}

impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
        self.visible = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
        self.visible = false;
    }
}

/// Zastávka kruhu fokusu kolem ovládacího prvku.
pub(super) struct Stop<'a> {
    id: Id,
    content: Element<'a, Message>,
    /// Mezerník a Enter.
    activate: Option<Message>,
    left: Option<Message>,
    right: Option<Message>,
    up: Option<Message>,
    down: Option<Message>,
    home: Option<Message>,
    end: Option<Message>,
    /// Tab prvek přeskočí, i když není zašedlý (neaktivní oddíl navigace).
    skipped: bool,
    color: Color,
    radius: f32,
    /// Odstup vnější hrany rámečku od prvku.
    gap: Padding,
    /// Hlásí klik oknu Nastavení (dotaz nad ním ne, kruh Nastavení na něj počká).
    tracked: bool,
    /// Prvek dotazu: klik na něj změní, co spustí Enter.
    in_prompt: bool,
}

impl<'a> Stop<'a> {
    fn new(id: Id, content: Element<'a, Message>, color: Color) -> Self {
        Self {
            id,
            content,
            activate: None,
            left: None,
            right: None,
            up: None,
            down: None,
            home: None,
            end: None,
            skipped: false,
            color,
            radius: style::RADIUS_ROW,
            gap: RING_GAP.into(),
            tracked: true,
            in_prompt: false,
        }
    }

    pub(super) fn on_activate(mut self, message: Option<Message>) -> Self {
        self.activate = message;
        self
    }

    /// Šipky vlevo a vpravo: předchozí a další možnost.
    pub(super) fn on_sides(mut self, left: Option<Message>, right: Option<Message>) -> Self {
        self.left = left;
        self.right = right;
        self
    }

    pub(super) fn on_vertical(mut self, up: Option<Message>, down: Option<Message>) -> Self {
        self.up = up;
        self.down = down;
        self
    }

    pub(super) fn on_ends(mut self, home: Option<Message>, end: Option<Message>) -> Self {
        self.home = home;
        self.end = end;
        self
    }

    /// Tab prvek přeskočí; fokus mu dá jen klik nebo přesun přímo na něj.
    pub(super) fn skipped(mut self, skipped: bool) -> Self {
        self.skipped = skipped;
        self
    }

    /// Rámeček uvnitř prvku, kde by ho okraj posuvné plochy ořízl.
    pub(super) fn inset(mut self) -> Self {
        self.gap = Padding::ZERO;
        self
    }

    /// Prvek bez vlastního okraje (textový odkaz, hlavička karty): rámeček se textu nedotýká.
    /// Rozložení se nemění, místo kolem prvku už je.
    pub(super) fn airy(mut self, vertical: f32, horizontal: f32) -> Self {
        self.gap = [vertical, horizontal].into();
        self
    }

    pub(super) fn untracked(mut self) -> Self {
        self.tracked = false;
        self
    }

    fn in_prompt(mut self) -> Self {
        self.tracked = false;
        self.in_prompt = true;
        self
    }

    fn enabled(&self) -> bool {
        [
            &self.activate,
            &self.left,
            &self.right,
            &self.up,
            &self.down,
            &self.home,
            &self.end,
        ]
        .into_iter()
        .any(Option::is_some)
    }

    fn message(&self, key: &Key) -> Option<&Message> {
        match key {
            Key::Named(Named::ArrowLeft) => self.left.as_ref(),
            Key::Named(Named::ArrowRight) => self.right.as_ref(),
            Key::Named(Named::ArrowUp) => self.up.as_ref(),
            Key::Named(Named::ArrowDown) => self.down.as_ref(),
            Key::Named(Named::Home) => self.home.as_ref(),
            Key::Named(Named::End) => self.end.as_ref(),
            key if activates(key) => self.activate.as_ref(),
            _ => None,
        }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Stop<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focus>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Focus::new(&self.id))
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.state.downcast_mut::<Focus>().retarget(&self.id);
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<Focus>();
        // Zašedlý prvek Tab přeskočí; fokus mu ale zůstane, ať během čekání neuteče jinam.
        let step = Step::when(self.enabled() && !self.skipped);
        state.report(step, layout.bounds(), operation);
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        });
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let state = tree.state.downcast_mut::<Focus>();
        if pressed(event) {
            // Klik na prvek, který fokus má, ho nevezme, ani když se zrovna ovládat nedá
            // (nahrávání zkratky).
            let over = (self.enabled() || state.focused) && cursor.is_over(layout.bounds());
            let before = state.focused;
            state.press(over, self.tracked, shell);
            if self.in_prompt && state.focused != before {
                shell.publish(Message::PromptPressed(self.id.clone(), over));
            }
            return;
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat,
            ..
        }) = event
            && state.focused
            && !shell.is_event_captured()
            && plain(*modifiers)
        {
            state.show(key, self.tracked, shell);
            // Podržená klávesa akci neopakuje; šipky ano.
            if *repeat && activates(key) {
                shell.capture_event();
            } else if let Some(message) = self.message(key) {
                shell.publish(message.clone());
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let focus = tree.state.downcast_ref::<Focus>();
        if focus.focused && focus.visible {
            // Vlastní vrstva: rámeček je nad obsahem prvku.
            renderer.with_layer(*viewport, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: layout.bounds().expand(self.gap),
                        border: Border {
                            color: self.color,
                            width: RING_WIDTH,
                            radius: (self.radius + self.gap.top).into(),
                        },
                        ..renderer::Quad::default()
                    },
                    Color::TRANSPARENT,
                );
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<Stop<'a>> for Element<'a, Message> {
    fn from(stop: Stop<'a>) -> Self {
        Element::new(stop)
    }
}

/// Obal, ve kterém šipky nahoru a dolů patří prvku s fokusem: krokují číslo, nebo nedělají nic
/// (jinak by přepnuly oddíl Nastavení). Bez fokusu uvnitř je propustí.
pub(super) struct Arrows<'a> {
    content: Element<'a, Message>,
    up: Option<Message>,
    down: Option<Message>,
    /// Klávesy s Altem (posun položky seznamu) místo samotných šipek.
    alt: bool,
}

impl<'a> Arrows<'a> {
    pub(super) fn new(
        content: impl Into<Element<'a, Message>>,
        up: Option<Message>,
        down: Option<Message>,
    ) -> Self {
        Self {
            content: content.into(),
            up,
            down,
            alt: false,
        }
    }

    /// Totéž pro Alt+šipky; samotné šipky propustí.
    pub(super) fn with_alt(
        content: impl Into<Element<'a, Message>>,
        up: Option<Message>,
        down: Option<Message>,
    ) -> Self {
        Self {
            alt: true,
            ..Self::new(content, up, down)
        }
    }
}

/// Má některý prvek uvnitř fokus?
struct HasFocus(bool);

impl Operation for HasFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Arrows<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
            return;
        };
        let message = match key {
            Key::Named(Named::ArrowUp) => &self.up,
            Key::Named(Named::ArrowDown) => &self.down,
            _ => return,
        };
        let held = if self.alt {
            modifiers.alt() && !modifiers.control() && !modifiers.logo()
        } else {
            plain(*modifiers)
        };
        if shell.is_event_captured() || !held {
            return;
        }
        let mut focus = HasFocus(false);
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut focus);
        if focus.0 {
            if let Some(message) = message {
                shell.publish(message.clone());
            }
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<Arrows<'a>> for Element<'a, Message> {
    fn from(arrows: Arrows<'a>) -> Self {
        Element::new(arrows)
    }
}

/// Obal zašedlého ovládacího prvku: klik ani Tab na něj nejde. Hlavně kvůli poli: `text_input` bez `on_input` se jinak dál hlásí jako prvek
/// s fokusem a klik mu ho dá, i když do něj psát nejde. Obal je kolem pole pořád (`off` říká,
/// jestli je zašedlé), aby pole při změně nepřišlo o svůj stav.
pub(super) struct Inert<'a> {
    content: Element<'a, Message>,
    off: bool,
}

impl<'a> Inert<'a> {
    pub(super) fn new(content: impl Into<Element<'a, Message>>, off: bool) -> Self {
        Self {
            content: content.into(),
            off,
        }
    }
}

/// Operace bez fokusu: ostatní (text pole, id) projde.
struct WithoutFocus<'a>(&'a mut dyn Operation);

impl Operation for WithoutFocus<'_> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        self.0
            .traverse(&mut |operation| operate(&mut WithoutFocus(operation)));
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        self.0.container(id, bounds);
    }

    fn text_input(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn TextInput) {
        self.0.text_input(id, bounds, state);
    }

    fn text(&mut self, id: Option<&Id>, bounds: Rectangle, text: &str) {
        self.0.text(id, bounds, text);
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Inert<'_> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let content = self.content.as_widget_mut();
        let tree = &mut tree.children[0];
        if self.off {
            content.operate(tree, layout, renderer, &mut WithoutFocus(operation));
        } else {
            content.operate(tree, layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.off && pressed(event) {
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.off {
            return mouse::Interaction::default();
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        // Zašedlý prvek nabídku neukáže.
        if self.off {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<Inert<'a>> for Element<'a, Message> {
    fn from(inert: Inert<'a>) -> Self {
        Element::new(inert)
    }
}

/// Rozbalovací nabídka ovládaná myší i klávesnicí. Vypadá jako `pick_list` (stejné styly
/// i seznam), ten ale klávesnicí otevřít ani procházet nejde.
///
/// Nabídka s hledáním (`search`) po otevření bere psaní: ukazuje jen položky, které obsahují
/// všechna napsaná slova, a po [`MENU_ROWS`] se posouvá šipkami i kolečkem.
///
/// Esc vyřizuje aplikace (`escape_step`): zvýší `epoch` a nabídka se zavře beze změny.
pub(super) struct Select<'a, T> {
    id: Id,
    options: Vec<T>,
    selected: Option<T>,
    on_select: Box<dyn Fn(T) -> Message + 'a>,
    search: Option<Search<'a, T>>,
    /// Řádky otevřené nabídky.
    shown: Vec<Shown<T>>,
    /// Výběr nabídku nezavře (zaškrtává se víc položek).
    stay: bool,
    /// Tab na nabídku dojde až za prvkem, který je po ní.
    late: bool,
    epoch: usize,
    font: Font,
    size: f32,
    padding: Padding,
    style: pick_list::StyleFn<'a, iced::Theme>,
    menu_style: menu::StyleFn<'a, iced::Theme>,
}

/// Řádek otevřené nabídky: položka a popisek zkrácený na šířku nabídky. Bez položky je to jen
/// sdělení, že hledání nic nenašlo.
#[derive(Clone)]
struct Shown<T> {
    option: Option<T>,
    label: String,
}

impl<T> std::fmt::Display for Shown<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// Položka z textu, který uživatel napsal do hledání.
type Custom<'a, T> = Box<dyn Fn(&str) -> Option<T> + 'a>;

/// Hledání psaním v nabídce [`Select`].
struct Search<'a, T> {
    /// Položky za `options`; může jich být hodně, proto se nekopírují.
    more: &'a [T],
    /// Položka z napsaného textu, který v nabídce není; `None` = jiné než známé vybrat nejde.
    custom: Custom<'a, T>,
    width: f32,
}

/// Kolik řádků má nabídka s hledáním.
const MENU_ROWS: usize = 9;
/// Nejširší nabídka s hledáním; delší cesty se zkrátí uprostřed.
const MENU_MAX: f32 = 520.0;

/// Stav nabídky.
struct SelectState {
    focus: Focus,
    menu: menu::State,
    /// Sdílí ho obsah nabídky (výběr položky) a její obal (klik mimo).
    open: Cell<bool>,
    hovered: Option<usize>,
    epoch: usize,
    status: Option<pick_list::Status>,
    /// Napsaný text, pořadí položek, které mu odpovídají, a první viditelná z nich.
    query: String,
    matches: Vec<usize>,
    offset: Cell<usize>,
    /// Šířka otevřené nabídky s hledáním: podle nejdelšího řádku, který už ukázala.
    menu_width: f32,
}

type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;

impl<T: Clone + ToString + PartialEq> Select<'_, T> {
    fn position(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.options.iter().position(|option| option == selected)
    }

    /// Položka nabídky s hledáním.
    fn option(&self, index: usize) -> Option<&T> {
        let more = self.search.as_ref().map_or(&[][..], |search| search.more);
        self.options
            .get(index)
            .or_else(|| more.get(index.checked_sub(self.options.len())?))
    }

    /// Nabídka s hledáním: vybere položky podle napsaného textu a ukáže začátek, nebo vybranou.
    fn find(&self, state: &mut SelectState) {
        if self.search.is_none() {
            return;
        }
        state.matches = self.matching(&state.query);
        let idle = state.query.trim().is_empty();
        let selected = idle.then_some(self.selected.as_ref()).flatten();
        let at = selected.and_then(|selected| {
            let mut matches = state.matches.iter();
            matches.position(|index| self.option(*index) == Some(selected))
        });
        state.offset.set(0);
        state.hovered = None;
        self.point(state, at.unwrap_or(0));
    }

    /// Pořadí položek, které obsahují všechna slova dotazu.
    fn matching(&self, query: &str) -> Vec<usize> {
        let query = samar_core::fold_text(query);
        let words: Vec<&str> = query.split_whitespace().collect();
        let more = self.search.as_ref().map_or(&[][..], |search| search.more);
        self.options
            .iter()
            .chain(more)
            .enumerate()
            .filter(|(_, option)| {
                words.is_empty() || {
                    let label = samar_core::fold_text(&option.to_string());
                    words.iter().all(|word| label.contains(word))
                }
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Kolik řádků nabídka s hledáním má: nalezené a případně napsaný text jako nová položka.
    fn rows(&self, state: &SelectState) -> usize {
        state.matches.len() + usize::from(self.custom(state).is_some())
    }

    /// Nová položka z napsaného textu, pokud v nabídce ještě není.
    fn custom(&self, state: &SelectState) -> Option<T> {
        let query = state.query.trim();
        let search = self.search.as_ref().filter(|_| !query.is_empty())?;
        let exists = state.matches.iter().any(|index| {
            self.option(*index)
                .is_some_and(|option| option.to_string() == query)
        });
        if exists { None } else { (search.custom)(query) }
    }

    fn row(&self, state: &SelectState, index: usize) -> Option<T> {
        match state.matches.get(index) {
            Some(option) => self.option(*option).cloned(),
            None if index == state.matches.len() => self.custom(state),
            None => None,
        }
    }

    /// Zvýrazní řádek `index` nabídky s hledáním a posune ji, ať je vidět.
    fn point(&self, state: &mut SelectState, index: usize) {
        let offset = state.offset.get().min(index);
        let offset = offset.max((index + 1).saturating_sub(MENU_ROWS));
        state.offset.set(offset);
        state.hovered = Some(index - offset);
    }

    fn line_height(&self) -> f32 {
        text::LineHeight::default()
            .to_absolute(Pixels(self.size))
            .into()
    }

    fn text<C>(&self, content: C, bounds: Size) -> text::Text<C, Font> {
        text::Text {
            content,
            bounds,
            size: Pixels(self.size),
            line_height: text::LineHeight::default(),
            font: self.font,
            align_x: text::Alignment::Default,
            align_y: iced::alignment::Vertical::Center,
            shaping: text::Shaping::default(),
            wrapping: text::Wrapping::default(),
        }
    }

    fn open(&self, state: &mut SelectState, shell: &mut Shell<'_, Message>) {
        state.open.set(true);
        state.hovered = self.position();
        state.query.clear();
        state.menu_width = 0.0;
        self.find(state);
        if self.search.is_some() {
            shell.invalidate_layout();
        }
        shell.publish(Message::Settings(SettingsMessage::Menu(true)));
        shell.capture_event();
    }

    fn close(state: &mut SelectState, shell: &mut Shell<'_, Message>) {
        state.open.set(false);
        shell.publish(Message::Settings(SettingsMessage::Menu(false)));
        shell.capture_event();
    }

    /// Klávesa v nabídce s fokusem.
    fn key(
        &self,
        state: &mut SelectState,
        key: &Key,
        typed: &str,
        repeat: bool,
        shell: &mut Shell<'_, Message>,
    ) {
        if state.open.get() && self.search.is_some() {
            let edited = if matches!(key, Key::Named(Named::Backspace)) {
                state.query.pop().is_some()
            } else {
                state.query.push_str(typed);
                !typed.is_empty()
            };
            if edited {
                self.find(state);
                shell.invalidate_layout();
                shell.request_redraw();
            }
            if edited || matches!(key, Key::Named(Named::Backspace)) {
                shell.capture_event();
                return;
            }
        }
        if activates(key) && repeat {
            shell.capture_event();
            return;
        }
        if !state.open.get() {
            if activates(key) || matches!(key, Key::Named(Named::ArrowDown)) {
                self.open(state, shell);
            }
            return;
        }
        let searching = self.search.is_some();
        let count = if searching {
            self.rows(state)
        } else {
            self.options.len()
        };
        let last = count.saturating_sub(1);
        // Zvýrazněný řádek je v nabídce s hledáním počítaný od prvního viditelného.
        let hovered = state.hovered.map(|index| index + state.offset.get());
        let target = match (key, hovered) {
            (Key::Named(Named::ArrowDown), Some(index)) => (index + 1).min(last),
            (Key::Named(Named::ArrowUp), Some(index)) => index.saturating_sub(1).min(last),
            (Key::Named(Named::ArrowDown | Named::Home), _) => 0,
            (Key::Named(Named::ArrowUp | Named::End), _) => last,
            (key, hovered) => {
                if activates(key) {
                    // Potvrzení dosavadní hodnoty nic nezapisuje.
                    let option = hovered.and_then(|index| {
                        if searching {
                            self.row(state, index)
                        } else {
                            self.options.get(index).cloned()
                        }
                    });
                    match option {
                        Some(option) if self.selected.as_ref() != Some(&option) => {
                            state.open.set(self.stay);
                            shell.publish((self.on_select)(option));
                            shell.capture_event();
                        }
                        _ => Self::close(state, shell),
                    }
                }
                return;
            }
        };
        if searching {
            self.point(state, target);
        } else {
            state.hovered = Some(target);
        }
        shell.request_redraw();
        shell.capture_event();
    }
}

impl<T: Clone + ToString + PartialEq> Widget<Message, iced::Theme, iced::Renderer>
    for Select<'_, T>
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SelectState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SelectState {
            focus: Focus::new(&self.id),
            menu: menu::State::default(),
            open: Cell::new(false),
            hovered: None,
            epoch: self.epoch,
            status: None,
            query: String::new(),
            matches: Vec::new(),
            offset: Cell::new(0),
            menu_width: 0.0,
        })
    }

    fn diff(&self, tree: &mut widget::Tree) {
        let state = tree.state.downcast_mut::<SelectState>();
        if state.focus.retarget(&self.id) || state.epoch != self.epoch {
            state.open.set(false);
            state.epoch = self.epoch;
        }
        // Výběr změnil položky nabídky, která zůstala otevřená: zvýrazněný řádek se nehne.
        if self.stay && state.open.get() && self.search.is_some() {
            state.matches = self.matching(&state.query);
            let rows = self.rows(state);
            let offset = state.offset.get().min(rows.saturating_sub(MENU_ROWS));
            state.offset.set(offset);
            let last = (rows - offset).saturating_sub(1);
            state.hovered = state.hovered.map(|index| index.min(last));
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let height = self.line_height();
        // Dlouhý seznam se kvůli šířce neměří, má ji pevnou.
        if let Some(search) = &self.search {
            let size = Size::new(search.width, height + self.padding.y());
            return layout::Node::new(limits.max_width(search.width).resolve(
                Length::Fill,
                Length::Shrink,
                size,
            ));
        }
        let widest = self
            .options
            .iter()
            .map(|option| {
                let label = option.to_string();
                let text = self.text(label.as_str(), Size::new(f32::INFINITY, height));
                Paragraph::with_text(text).min_width()
            })
            .fold(0.0, f32::max);
        // Vpravo je místo na šipku.
        let intrinsic = Size::new(widest + self.size + self.padding.left, height);
        layout::Node::new(
            limits
                .width(Length::Shrink)
                .shrink(self.padding)
                .resolve(Length::Shrink, Length::Shrink, intrinsic)
                .expand(self.padding),
        )
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        _renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<SelectState>();
        if let Some(selected) = &self.selected {
            operation.text(None, layout.bounds(), &selected.to_string());
        }
        let step = if self.late { Step::Late } else { Step::Yes };
        state.focus.report(step, layout.bounds(), operation);
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<SelectState>();
        let over = cursor.is_over(layout.bounds());
        if pressed(event) {
            state.focus.press(over, true, shell);
            // S otevřenou nabídkou sem klik nedojde, vezme si ho [`Dismiss`].
            if over {
                self.open(state, shell);
            }
        } else if let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat,
            text,
            ..
        }) = event
            && state.focus.focused
            && !shell.is_event_captured()
            && plain(*modifiers)
        {
            state.focus.show(key, true, shell);
            let typed: String = match (text, key) {
                (Some(text), _) => text.chars().filter(|c| !c.is_control()).collect(),
                (None, Key::Character(text)) => text.to_string(),
                (None, Key::Named(Named::Space)) => " ".to_owned(),
                _ => String::new(),
            };
            self.key(state, key, &typed, *repeat, shell);
        }
        // Fokus má stejný rámeček jako otevřená nabídka a textové pole.
        let status = if state.open.get() || (state.focus.focused && state.focus.visible) {
            pick_list::Status::Opened { is_hovered: over }
        } else if over {
            pick_list::Status::Hovered
        } else {
            pick_list::Status::Active
        };
        if state.status != Some(status) {
            state.status = Some(status);
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<SelectState>();
        let status = match state.status {
            _ if state.open.get() || (state.focus.focused && state.focus.visible) => {
                pick_list::Status::Opened { is_hovered: false }
            }
            Some(status) => status,
            None => pick_list::Status::Active,
        };
        let look = (self.style)(theme, status);
        let bounds = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: look.border,
                ..renderer::Quad::default()
            },
            look.background,
        );
        let height = self.line_height();
        renderer.fill_text(
            text::Text {
                font: <iced::Renderer as text::Renderer>::ICON_FONT,
                align_x: text::Alignment::Right,
                shaping: text::Shaping::Basic,
                ..self.text(
                    <iced::Renderer as text::Renderer>::ARROW_DOWN_ICON.to_string(),
                    Size::new(bounds.width, height),
                )
            },
            Point::new(
                bounds.x + bounds.width - self.padding.right,
                bounds.center_y(),
            ),
            look.handle_color,
            *viewport,
        );
        if self.search.is_some() {
            // Dlouhá cesta se zkrátí uprostřed, celá je v bublině.
            let room = Size::new(bounds.width - self.padding.x() - self.size, height);
            let (label, color) = if !state.open.get() {
                let label = self.selected.as_ref().map(ToString::to_string);
                let label = label.unwrap_or_default();
                let label = ellipsize_middle(&label, self.font, self.size, room.width);
                (label, look.text_color)
            } else if state.query.is_empty() {
                let count = state.matches.len();
                (format!("Piš a hledej ({count})…"), look.placeholder_color)
            } else {
                (format!("{}▏", state.query), look.text_color)
            };
            let origin = Point::new(bounds.x + self.padding.left, bounds.center_y());
            let clip = Rectangle::new(
                Point::new(origin.x, bounds.y),
                Size::new(room.width, bounds.height),
            );
            if let Some(clip) = clip.intersection(viewport) {
                let label = text::Text {
                    wrapping: text::Wrapping::None,
                    ..self.text(label, room)
                };
                renderer.fill_text(label, origin, color, clip);
            }
        } else if let Some(selected) = &self.selected {
            let room = Size::new(bounds.width - self.padding.x(), height);
            renderer.fill_text(
                self.text(selected.to_string(), room),
                Point::new(bounds.x + self.padding.left, bounds.center_y()),
                look.text_color,
                *viewport,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let state = tree.state.downcast_mut::<SelectState>();
        if !state.open.get() {
            return None;
        }
        let bounds = layout.bounds();
        let position = layout.position() + translation;
        let rows = self.search.as_ref().map(|_| self.rows(state));
        let items: Vec<T> = match rows {
            Some(rows) => {
                let first = state.offset.get();
                (first..rows.min(first + MENU_ROWS))
                    .filter_map(|index| self.row(state, index))
                    .collect()
            }
            None => self.options.clone(),
        };
        let mut labels: Vec<String> = items.iter().map(ToString::to_string).collect();
        let mut place = (position, bounds.width);
        if rows.is_some() {
            // Nabídka je širší než pole, jen když má co ukázat; doleva, vpravo je kraj okna.
            let widest = labels
                .iter()
                .map(|label| text_width(label, self.font, self.size))
                .fold(0.0, f32::max);
            let wanted = (widest + self.padding.x() + 4.0).min(MENU_MAX);
            state.menu_width = state.menu_width.max(wanted).max(bounds.width);
            let width = state
                .menu_width
                .min((viewport.width - 16.0).max(bounds.width));
            let right = viewport.x + viewport.width - 8.0;
            place = (
                Point::new(position.x.min(right - width).max(viewport.x), position.y),
                width,
            );
            let room = width - self.padding.x();
            labels = ellipsize_rows(&labels, self.font, self.size, room);
        }
        self.shown = items
            .into_iter()
            .map(Some)
            .zip(labels)
            .map(|(option, label)| Shown { option, label })
            .collect();
        if rows == Some(0) {
            self.shown.push(Shown {
                option: None,
                label: "Nic neodpovídá".to_owned(),
            });
        }
        let (position, width) = place;
        let (on_select, selected, stay) = (&self.on_select, &self.selected, self.stay);
        let open = &state.open;
        let scroll = rows.map(|rows| (&state.offset, rows.saturating_sub(MENU_ROWS)));
        let menu = menu::Menu::new(
            &mut state.menu,
            &self.shown,
            &mut state.hovered,
            move |row: Shown<T>| match row.option {
                Some(option) => {
                    open.set(stay && selected.as_ref() != Some(&option));
                    on_select(option)
                }
                None => {
                    open.set(false);
                    Message::Settings(SettingsMessage::Menu(false))
                }
            },
            None,
            &self.menu_style,
        )
        .width(width)
        .padding(self.padding)
        .font(self.font)
        .text_size(self.size);
        let menu = menu.overlay(position, *viewport, bounds.height, Length::Shrink);
        Some(overlay::Element::new(Box::new(Dismiss {
            menu,
            open,
            scroll,
        })))
    }
}

/// Otevřená nabídka. Klik mimo ni ji jen zavře: prvek pod ukazatelem ho nedostane, aby zavření
/// nabídky nic nepřepnulo.
struct Dismiss<'a> {
    menu: overlay::Element<'a, Message, iced::Theme, iced::Renderer>,
    open: &'a Cell<bool>,
    /// První viditelný řádek nabídky s hledáním a kam nejdál jde.
    scroll: Option<(&'a Cell<usize>, usize)>,
}

impl overlay::Overlay<Message, iced::Theme, iced::Renderer> for Dismiss<'_> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        self.menu.as_overlay_mut().layout(renderer, bounds)
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.menu
            .as_overlay()
            .draw(renderer, theme, style, layout, cursor);
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.menu
            .as_overlay_mut()
            .operate(layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if let (Some((offset, last)), Event::Mouse(mouse::Event::WheelScrolled { delta })) =
            (self.scroll, event)
            && cursor.is_over(layout.bounds())
        {
            let up = match delta {
                mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => *y,
            };
            let now = offset.get();
            let next = if up > 0.0 {
                now.saturating_sub(1)
            } else {
                (now + 1).min(last)
            };
            if up != 0.0 && next != now {
                offset.set(next);
                shell.request_redraw();
            }
            shell.capture_event();
            return;
        }
        self.menu
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
        if !pressed(event) || shell.is_event_captured() {
            return;
        }
        if !cursor.is_over(layout.bounds()) {
            self.open.set(false);
            shell.publish(Message::Settings(SettingsMessage::Menu(false)));
        }
        shell.capture_event();
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.menu
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }

    fn index(&self) -> f32 {
        self.menu.as_overlay().index()
    }
}

impl<'a, T: Clone + ToString + PartialEq + 'a> From<Select<'a, T>> for Element<'a, Message> {
    fn from(select: Select<'a, T>) -> Self {
        Element::new(select)
    }
}

/// Klávesnice jen pro prvky otevřeného dialogu: prvek mimo něj ji vždy ztratí, uvnitř se případně
/// posune a za posledním prvkem začne znovu od prvního. Prvek mimo výřez odroluje do pohledu.
#[derive(Debug)]
pub(super) struct DialogFocus {
    dialog: Id,
    pass: Pass,
    /// Následující průchod do hloubky vede do dialogu.
    entering: bool,
    inside: bool,
    /// Posuvná plocha, do které vede následující průchod, a ta, ve které průchod je.
    ahead: Option<Scroller>,
    scroller: Option<Scroller>,
    /// Následující prvek s fokusem je zastávka, ne textové pole: zastaví se na ní Tab a má na ni
    /// dojít až za dalším prvkem?
    mark: Option<(bool, bool)>,
    /// Prvky dialogu, které už průchod viděl.
    seen: Vec<Seen>,
    focused: Option<usize>,
    reveal: Option<(Id, f32)>,
    /// Fokus se přesouvá bez rámečku (naposled se klikalo myší).
    quiet: bool,
    /// Odkud krokovat, když fokus nic nemá.
    from: Option<Id>,
}

/// Prvek dialogu, který může mít fokus.
#[derive(Debug)]
struct Seen {
    id: Option<Id>,
    /// Zastávka; `false` = textové pole.
    stop: bool,
    /// Zastaví se na něm Tab?
    step: bool,
    /// Dojde na něj Tab až za následujícím prvkem?
    late: bool,
    /// Je na stránce, ne v navigaci ani v hlavičce?
    body: bool,
}

#[derive(Debug, Clone)]
struct Scroller {
    id: Option<Id>,
    bounds: Rectangle,
    content: f32,
    offset: f32,
}

#[derive(Debug)]
enum Pass {
    /// Jen odebrat klávesnici polím mimo dialog.
    Keep,
    /// O jeden prvek dál, s `true` zpět.
    Step(bool),
    /// Na daný prvek, je-li v dialogu; s `page` jinak na první prvek stránky.
    Go { id: Option<Id>, page: bool },
    /// Nemá-li fokus nic, vrátit ho prvku `at`, jinak nejbližšímu z pořadí `order`.
    Restore { at: Id, order: Vec<Id> },
    /// Dát klávesnici prvku s tímto pořadím.
    Move(usize),
}

impl DialogFocus {
    fn new(dialog: Id, pass: Pass) -> Self {
        Self {
            dialog,
            pass,
            entering: false,
            inside: false,
            ahead: None,
            scroller: None,
            mark: None,
            seen: Vec::new(),
            focused: None,
            reveal: None,
            quiet: false,
            from: None,
        }
    }

    /// Prvek, od kterého se krokuje, když ho mezitím přestavba okna o fokus připravila.
    pub(super) fn from(mut self, id: Option<Id>) -> Self {
        self.from = id;
        self
    }

    /// Přesun nevyvolala klávesnice: zastávka dostane fokus bez rámečku.
    pub(super) fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    pub(super) fn keep() -> Self {
        Self::new(dialog_id(), Pass::Keep)
    }

    /// Další prvek Nastavení, s `back` předchozí.
    pub(super) fn step(back: bool) -> Self {
        Self::new(dialog_id(), Pass::Step(back))
    }

    /// Totéž v dotazu nad Nastavením.
    pub(super) fn step_in_prompt(back: bool) -> Self {
        Self::new(prompt_dialog_id(), Pass::Step(back))
    }

    /// Zjistí, co má fokus v právě otevřeném dotazu; prvky mimo něj fokus ztratí.
    pub(super) fn look_in_prompt() -> Self {
        Self::new(prompt_dialog_id(), Pass::Keep)
    }

    /// Totéž v jiném ohraničeném místě okna (pruh konfliktu s diskem).
    pub(super) fn step_in(place: Id, back: bool) -> Self {
        Self::new(place, Pass::Step(back))
    }

    pub(super) fn go(id: Id) -> Self {
        Self::new(
            dialog_id(),
            Pass::Go {
                id: Some(id),
                page: false,
            },
        )
    }

    /// Na prvek stránky `id`; když tam není (nebo `None`), na první prvek stránky.
    pub(super) fn enter(id: Option<Id>) -> Self {
        Self::new(dialog_id(), Pass::Go { id, page: true })
    }

    pub(super) fn restore(at: Id, order: Vec<Id>) -> Self {
        Self::new(dialog_id(), Pass::Restore { at, order })
    }

    fn position(&self, id: &Id) -> Option<usize> {
        self.seen
            .iter()
            .position(|seen| seen.id.as_ref() == Some(id))
    }

    /// Kam klávesnici dát podle toho, co první průchod viděl.
    fn target(&self) -> Option<usize> {
        let count = self.seen.len();
        let steps = |index: &usize| self.seen.get(*index).is_some_and(|seen| seen.step);
        let start = self
            .focused
            .or_else(|| self.from.as_ref().and_then(|id| self.position(id)));
        match &self.pass {
            Pass::Keep | Pass::Move(_) => None,
            Pass::Step(back) => {
                let mut order: Vec<usize> = (0..count).collect();
                for index in 1..count {
                    if self.seen[index - 1].late {
                        order.swap(index - 1, index);
                    }
                }
                let start = start.and_then(|at| order.iter().position(|index| *index == at));
                if *back {
                    order.rotate_left(start.unwrap_or(0));
                    order.into_iter().rev().find(|index| steps(index))
                } else {
                    order.rotate_left(start.map_or(0, |at| at + 1));
                    order.into_iter().find(|index| steps(index))
                }
            }
            Pass::Go { id, page } => id.as_ref().and_then(|id| self.position(id)).or_else(|| {
                self.seen
                    .iter()
                    .position(|seen| *page && seen.body && seen.step)
            }),
            Pass::Restore { .. } if self.focused.is_some() => None,
            // Původní prvek i zašedlý, náhradní jen takový, na kterém se dá něco dělat.
            Pass::Restore { at, order } => self.position(at).or_else(|| {
                let old = order.iter().position(|id| id == at)?;
                let after = order[old + 1..].iter();
                let before = order[..old].iter().rev();
                after
                    .chain(before)
                    .find_map(|id| self.position(id).filter(steps))
            }),
        }
    }

    fn report(&self) -> FocusReport {
        FocusReport {
            at: self
                .focused
                .and_then(|index| self.seen.get(index))
                .filter(|seen| seen.stop)
                .and_then(|seen| seen.id.clone()),
            order: self
                .seen
                .iter()
                .filter_map(|seen| seen.id.clone())
                .collect(),
            prompt: self.dialog == prompt_dialog_id(),
        }
    }

    /// Posun plochy, ve které prvek je, aby byl celý vidět; `None` = už je.
    fn reveal(&self, bounds: Rectangle) -> Option<(Id, f32)> {
        let scroller = self.scroller.as_ref()?;
        let id = scroller.id.clone()?;
        let moved = nearest_offset(scroller.bounds, scroller.content, scroller.offset, bounds)?;
        Some((id, moved))
    }
}

/// Nejmenší posun plochy `view` s obsahem vysokým `content`, po kterém je prvek `target` celý
/// vidět i s okrajem; `None` = už je. Prvek vyšší než plocha začne u jejího horního okraje.
pub(super) fn nearest_offset(
    view: Rectangle,
    content: f32,
    offset: f32,
    target: Rectangle,
) -> Option<f32> {
    let top = target.y - offset - REVEAL_MARGIN;
    let bottom = target.y + target.height - offset + REVEAL_MARGIN;
    let moved = if top < view.y || bottom - top > view.height {
        offset + top - view.y
    } else if bottom > view.y + view.height {
        offset + bottom - view.y - view.height
    } else {
        return None;
    };
    let moved = moved.clamp(0.0, (content - view.height).max(0.0));
    ((moved - offset).abs() > 0.5).then_some(moved)
}

impl<T: From<FocusReport> + 'static> Operation<T> for DialogFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let outside = self.inside;
        let scroller = self.scroller.clone();
        self.inside |= std::mem::take(&mut self.entering);
        if let Some(ahead) = self.ahead.take() {
            self.scroller = Some(ahead);
        }
        operate(self);
        self.inside = outside;
        self.scroller = scroller;
    }

    fn container(&mut self, id: Option<&Id>, _bounds: Rectangle) {
        self.entering = id == Some(&self.dialog);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.ahead = Some(Scroller {
            id: id.cloned(),
            bounds,
            content: content_bounds.height,
            offset: translation.y,
        });
    }

    fn custom(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn std::any::Any) {
        self.mark = state.downcast_mut::<StopMark>().map(|mark| {
            mark.quiet = self.quiet;
            (mark.step, mark.late)
        });
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        let mark = self.mark.take();
        if !self.inside {
            if state.is_focused() {
                state.unfocus();
            }
            return;
        }
        let index = self.seen.len();
        self.seen.push(Seen {
            id: id.cloned(),
            stop: mark.is_some(),
            step: mark.is_none_or(|(step, _)| step),
            late: mark.is_some_and(|(_, late)| late),
            body: self
                .scroller
                .as_ref()
                .is_some_and(|scroller| scroller.id == Some(settings_body_id())),
        });
        match self.pass {
            Pass::Move(target) if target == index => {
                state.focus();
                self.focused = Some(index);
                self.reveal = self.reveal(bounds);
            }
            Pass::Move(_) if state.is_focused() => state.unfocus(),
            _ if state.is_focused() => self.focused = Some(index),
            _ => {}
        }
    }

    fn finish(&self) -> Outcome<T> {
        if !matches!(self.pass, Pass::Move(_)) {
            return match self.target() {
                Some(target) => Outcome::Chain(Box::new(
                    Self::new(self.dialog.clone(), Pass::Move(target)).quiet(self.quiet),
                )),
                None if self.dialog == prompt_dialog_id() => Outcome::Some(T::from(self.report())),
                None => Outcome::None,
            };
        }
        // Dotaz nad Nastavením kruh okna nemění: po zavření se fokus vrátí, kde byl.
        let reports = self.dialog == dialog_id() || self.dialog == prompt_dialog_id();
        let report = reports.then(|| self.report());
        match (&self.reveal, report) {
            (Some((id, offset)), report) => Outcome::Chain(Box::new(Reveal {
                id: id.clone(),
                offset: *offset,
                report,
            })),
            (None, Some(report)) => Outcome::Some(T::from(report)),
            (None, None) => Outcome::None,
        }
    }
}
/// Posune plochu k prvku, který dostal fokus, a pak o něm dá vědět.
struct Reveal {
    id: Id,
    offset: f32,
    report: Option<FocusReport>,
}

impl<T: From<FocusReport> + 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.id) {
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(self.offset),
            });
        }
    }

    fn finish(&self) -> Outcome<T> {
        match &self.report {
            Some(report) => Outcome::Some(T::from(report.clone())),
            None => Outcome::None,
        }
    }
}

/// Zpráva předchozí a další možnosti kolem vybrané; bez vybrané je další ta první.
pub(super) fn neighbours<T>(
    options: &[T],
    current: Option<usize>,
    message: impl Fn(&T) -> Message,
) -> (Option<Message>, Option<Message>) {
    let next = current.map_or(0, |index| index + 1);
    let previous = current.and_then(|index| index.checked_sub(1));
    (
        previous.and_then(|index| options.get(index)).map(&message),
        options.get(next).map(&message),
    )
}

impl Samar {
    /// Zastávka bez akcí; doplní je `on_activate`, `on_sides` a `on_vertical`.
    pub(super) fn bare_stop<'a>(
        &self,
        id: Id,
        content: impl Into<Element<'a, Message>>,
    ) -> Stop<'a> {
        Stop::new(id, content.into(), style::color(self.theme.colors.accent))
    }

    /// Ovládací prvek Nastavení v kruhu fokusu: mezerník a Enter pošlou `message`, tedy totéž
    /// co klik. Bez zprávy je prvek zašedlý a Tab ho přeskočí.
    pub(super) fn stop<'a>(
        &self,
        id: Id,
        content: impl Into<Element<'a, Message>>,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        self.bare_stop(id, content).on_activate(message).into()
    }

    /// Textový odkaz s bublinou v kruhu fokusu.
    pub(super) fn stop_link<'a>(
        &'a self,
        id: Id,
        label: &str,
        active: bool,
        message: Message,
        tip: String,
    ) -> Element<'a, Message> {
        let link = self.with_tip(self.link_small(label, active, message.clone()), tip);
        self.stop_text(id, link, Some(message))
    }

    /// [`Self::stop`] pro prvek, který je jen text bez okraje.
    pub(super) fn stop_text<'a>(
        &self,
        id: Id,
        content: impl Into<Element<'a, Message>>,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        self.bare_stop(id, content)
            .on_activate(message)
            .airy(RING_GAP, 5.0)
            .into()
    }

    /// Je nahoře dotaz nebo dialog s poli (úkol, šablona, vlastnosti, import, vstup skriptu)?
    pub(super) fn dialog_on_top(&self) -> bool {
        self.overlay.is_none()
            && self.menu.is_none()
            && self.editor_menu.is_none()
            && self.overlay_open()
    }

    /// Který dotaz nebo dialog je nahoře: změna znamená, že se otevřel jiný.
    pub(super) fn dialog_kind(&self) -> Option<(Option<std::mem::Discriminant<Prompt>>, usize)> {
        let form = [
            self.template_dialog.is_some(),
            self.script_input.is_some(),
            self.meta_edit.is_some(),
            self.importer.is_some(),
            self.task_dialog.is_some(),
        ];
        self.dialog_on_top().then(|| {
            (
                self.prompt.as_ref().map(std::mem::discriminant),
                form.iter().position(|open| *open).unwrap_or(form.len()),
            )
        })
    }

    /// Enter mimo pole a tlačítka: potvrdí dialog s poli. Dotazy s tlačítky řeší
    /// [`Samar::prompt_enter`].
    pub(super) fn dialog_submit(&self) -> Option<Message> {
        if !self.dialog_on_top() || self.form_menu {
            return None;
        }
        if let Some(prompt) = &self.prompt {
            return match prompt {
                Prompt::Style { .. } => Some(Message::PromptCancel),
                _ => Some(Message::PromptSubmit),
            };
        }
        if self.settings.is_some() {
            None
        } else if self.template_dialog.is_some() {
            Some(Message::Template(TemplateMessage::Accept))
        } else if self.script_input.is_some() {
            Some(Message::Script(ScriptMessage::Submit))
        } else if self.meta_edit.is_some() {
            Some(Message::MetaEdit(MetaEditMessage::Run))
        } else if self.importer.is_some() {
            Some(Message::Import(ImportMessage::Run))
        } else {
            Some(Message::TaskDialog(DialogMessage::Save))
        }
    }

    /// Tab a šipky do stran v dotazu nebo dialogu krouží mezi jeho poli a tlačítky.
    pub(super) fn settings_prompt_key(
        &self,
        key: &Key,
        modifiers: Modifiers,
        handled: bool,
    ) -> Option<Task<Message>> {
        if !self.dialog_on_top() || !plain(modifiers) {
            return None;
        }
        // Otevřený rozbalovací seznam si klávesy nechává, dokud ho Esc nezavře.
        if self.form_menu {
            let tab = matches!(key, Key::Named(Named::Tab));
            return tab.then(Task::none);
        }
        let back = match key {
            Key::Named(Named::Tab) => modifiers.shift(),
            Key::Named(Named::ArrowLeft) if !handled => true,
            Key::Named(Named::ArrowRight) if !handled => false,
            _ => return None,
        };
        Some(widget::operate(DialogFocus::step_in_prompt(back)))
    }

    /// Tlačítko dotazu v kruhu fokusu.
    pub(crate) fn prompt_stop<'a>(
        &self,
        content: Element<'a, Message>,
        message: Message,
    ) -> Element<'a, Message> {
        self.bare_stop(prompt_stop_id(&message), content)
            .on_activate(Some(message))
            .in_prompt()
            .into()
    }

    /// Textový odkaz dialogu v kruhu fokusu.
    pub(super) fn prompt_link<'a>(
        &'a self,
        label: &str,
        active: bool,
        message: Message,
    ) -> Element<'a, Message> {
        self.prompt_stop(self.link_small(label, active, message.clone()), message)
    }

    /// Rozbalovací nabídka dialogu v kruhu fokusu.
    pub(super) fn form_select<'a, T: Clone + ToString + PartialEq + 'a>(
        &self,
        name: impl std::fmt::Display,
        options: Vec<T>,
        selected: T,
        on_select: impl Fn(T) -> Message + 'a,
    ) -> Element<'a, Message> {
        self.select(
            stop_id("form", name),
            self.form_epoch,
            options,
            Some(selected),
            on_select,
        )
    }

    /// Malá nabídka v hlavičce vlastnosti postranního panelu. Tab na ni dojde až za hodnotou,
    /// která je pod ní.
    pub(super) fn compact_select<'a, T: Clone + ToString + PartialEq + 'a>(
        &self,
        id: Id,
        options: Vec<T>,
        selected: T,
        on_select: impl Fn(T) -> Message + 'a,
    ) -> Element<'a, Message> {
        let epoch = self.form_epoch;
        let mut select = self.build_select(id, epoch, options, Some(selected), on_select, None);
        select.size = style::small_size(self.theme.font.size);
        select.padding = [2, 6].into();
        select.late = true;
        select.into()
    }

    /// Rozbalovací nabídka Nastavení nebo dialogu.
    pub(super) fn select<'a, T: Clone + ToString + PartialEq + 'a>(
        &self,
        id: Id,
        epoch: usize,
        options: Vec<T>,
        selected: Option<T>,
        on_select: impl Fn(T) -> Message + 'a,
    ) -> Element<'a, Message> {
        self.build_select(id, epoch, options, selected, on_select, None)
            .into()
    }

    /// Nabídka s hledáním psaním: `head` a za nimi `more`; text, který v ní není, vybere jako
    /// novou položku `custom`. Se `stay` zůstane po výběru otevřená.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn search_select<'a, T: Clone + ToString + PartialEq + 'a>(
        &self,
        id: Id,
        epoch: usize,
        head: Vec<T>,
        more: &'a [T],
        selected: Option<T>,
        custom: impl Fn(&str) -> Option<T> + 'a,
        on_select: impl Fn(T) -> Message + 'a,
        stay: bool,
    ) -> Element<'a, Message> {
        let search = Search {
            more,
            custom: Box::new(custom),
            width: 260.0,
        };
        let mut select = self.build_select(id, epoch, head, selected, on_select, Some(search));
        select.stay = stay;
        select.into()
    }

    fn build_select<'a, T: Clone + ToString + PartialEq + 'a>(
        &self,
        id: Id,
        epoch: usize,
        options: Vec<T>,
        selected: Option<T>,
        on_select: impl Fn(T) -> Message + 'a,
        search: Option<Search<'a, T>>,
    ) -> Select<'a, T> {
        let theme = self.theme.clone();
        let menu_theme = self.theme.clone();
        Select {
            id,
            options,
            selected,
            on_select: Box::new(on_select),
            search,
            shown: Vec::new(),
            stay: false,
            late: false,
            epoch,
            font: self.ui_font.font,
            size: self.theme.font.size,
            padding: [5, 10].into(),
            style: Box::new(move |_, status| style::select(&theme, status)),
            menu_style: Box::new(move |_| style::select_menu(&menu_theme)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dá fokus zastávce, kterou potká, jako [`DialogFocus`].
    struct Give {
        quiet: bool,
    }

    impl Operation for Give {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn custom(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn std::any::Any) {
            if let Some(mark) = state.downcast_mut::<StopMark>() {
                mark.quiet = self.quiet;
            }
        }

        fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
            state.focus();
        }
    }

    #[test]
    fn a_quiet_move_never_shows_the_frame() {
        let bounds = Rectangle::with_size(Size::new(10.0, 10.0));
        let after = |focused, visible, quiet| {
            let mut stop = Focus::new(&Id::new("prvek"));
            (stop.focused, stop.visible) = (focused, visible);
            stop.report(Step::Yes, bounds, &mut Give { quiet });
            assert!(stop.focused);
            stop.visible
        };
        assert!(!after(false, false, true));
        // Klik fokus dal prvku sám a operace ho na něj přesouvá znovu.
        assert!(!after(true, false, true));
        // Rámeček z klávesnice tichá operace neschová a hlasitá ho ukáže.
        assert!(after(true, true, true));
        assert!(after(true, false, false) && after(false, false, false));
    }
}
