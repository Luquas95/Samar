//! Hlášky ve stavovém řádku (UX-23). Dva druhy:
//!
//! - **Chyba** (`Samar::notice`): barva `error`, zůstane, dokud ji uživatel nezavře (×) nebo ji
//!   nepřepíše jiná chyba.
//! - **Informace** (`Samar::info`, [`Samar::inform`]): průběh a výsledek akce („Exportováno…“,
//!   „Obnoveno…“), barva `fg`, sama zmizí po [`INFO_FOR`].
//!
//! Obě se kreslí na jeden řádek podle volného místa ([`Samar::status_line`]): když se hláška
//! nevejde, nejdřív zmizí tlumené údaje vedle ní a teprve pak se zkrátí výpustkou. Celá je vždy
//! v bublině.

use std::time::{Duration, Instant};

use iced::widget::{button, responsive, row, text};
use iced::{Color, Element};

use super::sidebar::{ellipsize, text_width};
use super::{Message, Samar};
use crate::style;

/// Jak dlouho je informační hláška vidět.
pub(crate) const INFO_FOR: Duration = Duration::from_secs(5);
/// Jak často se kontroluje, jestli informace nevypršela.
pub(crate) const INFO_TICK: Duration = Duration::from_millis(500);
/// Mezera mezi údaji stavového řádku.
const GAP: f32 = 16.0;
/// Vodorovný okraj křížku a mezera mezi ním a hláškou.
const CLOSE_PAD: f32 = 4.0;
/// Vodorovný okraj tlačítka „Zpět“.
const UNDO_PAD: f32 = 6.0;

/// Bublina „Zpět“ u odebrané položky seznamu.
pub(super) const UNDO_ITEM_TIP: &str = "Vrátit odebranou položku na její místo";

/// Informační hláška a kdy zmizí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Info {
    pub(crate) text: String,
    until: Instant,
    /// Cesta právě smazané položky: hláška nabídne „Zpět“, které ji vrátí z koše (UX-17).
    pub(crate) undo_trash: Option<String>,
    /// Hláška o odebrané položce seznamu v Nastavení: „Zpět“ ji vrátí.
    pub(crate) undo_item: bool,
}

/// Které údaje stavového řádku uvolní místo hlášce; první v pořadí zmizí první.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Yields {
    Index,
    Words,
    Cursor,
    Sync,
    Saved,
    Time,
}

/// Položka stavového řádku.
pub(crate) enum StatusItem<'a> {
    /// Údaj nebo tlačítko, které se nezkracuje.
    Fixed {
        element: Element<'a, Message>,
        /// Text prvku a jeho vodorovné okraje dohromady; z nich se počítá šířka.
        label: String,
        padding: f32,
        /// `None` = zůstane vždy.
        yields: Option<Yields>,
    },
    /// Hláška: vezme si zbylé místo a zkrátí se do něj.
    Message {
        text: String,
        color: Color,
        /// Má před sebou křížek, který ji zavře?
        close: bool,
    },
    /// Stav, který čeká na uživatele (chyba synchronizace, dotaz): odkaz, který zůstává vždy.
    /// Když se nevejde ani po skrytí tlumených údajů, zkrátí se výpustkou na celá slova.
    State {
        label: String,
        color: Color,
        /// Text bubliny: celý stav.
        tip: String,
        on_press: Message,
    },
}

impl<'a> StatusItem<'a> {
    pub(crate) fn fixed(
        element: impl Into<Element<'a, Message>>,
        label: impl Into<String>,
        yields: Option<Yields>,
    ) -> Self {
        Self::Fixed {
            element: element.into(),
            label: label.into(),
            padding: 0.0,
            yields,
        }
    }

    pub(crate) fn message(text: impl Into<String>, color: Color) -> Self {
        Self::Message {
            text: text.into(),
            color,
            close: false,
        }
    }

    fn yields(&self) -> Option<Yields> {
        match self {
            Self::Fixed { yields, .. } => *yields,
            Self::Message { .. } | Self::State { .. } => None,
        }
    }
}

/// Zkrácený text `shown` skončí celým slovem textu `full`, ne uprostřed slova.
fn whole_words(shown: String, full: &str) -> String {
    if shown == full {
        return shown;
    }
    let cut = shown.trim_end_matches('…');
    // Řez právě na hranici slova nechává poslední slovo celé.
    let at_boundary = full
        .strip_prefix(cut)
        .is_some_and(|rest| rest.starts_with(' '));
    let kept = if at_boundary {
        cut
    } else {
        match cut.rfind(' ') {
            Some(space) => &cut[..space],
            None => cut,
        }
    };
    format!("{}…", kept.trim_end().trim_end_matches(','))
}

/// Rozdělí šířku `room` mezi hlášky, které chtějí `wants`: kratší dostanou celou svou šířku,
/// o zbytek se rovným dílem podělí delší.
fn share(wants: &[f32], room: f32) -> Vec<f32> {
    let mut order: Vec<usize> = (0..wants.len()).collect();
    order.sort_by(|a, b| wants[*a].total_cmp(&wants[*b]));
    let mut shares = vec![0.0; wants.len()];
    let (mut left, mut waiting) = (room.max(0.0), wants.len() as f32);
    for index in order {
        shares[index] = wants[index].min(left / waiting);
        left -= shares[index];
        waiting -= 1.0;
    }
    shares
}

/// Věta hlášky, která se ukazuje; podrobnosti pod ní jsou jen v bublině.
fn sentence(message: &str) -> &str {
    message.lines().next().unwrap_or_default()
}

impl Samar {
    /// Text hlášky pro testy: informace, jinak chyba, jinak prázdný.
    #[cfg(test)]
    pub(crate) fn message(&self) -> String {
        self.info
            .as_ref()
            .map(|info| info.text.clone())
            .or_else(|| self.notice.clone())
            .unwrap_or_default()
    }

    /// Provede akci, která hlášku přepisuje (otevření poznámky). Neselže-li, dřívější hláška
    /// zůstane.
    pub(super) fn keeping_notice<T>(&mut self, action: impl FnOnce(&mut Self) -> T) -> T {
        let earlier = self.notice.take();
        let result = action(self);
        if self.notice.is_none() {
            self.notice = earlier;
        }
        result
    }

    /// Ukáže informační hlášku (sama zmizí). Případná chyba zůstává vidět vedle ní.
    pub(crate) fn inform(&mut self, message: impl Into<String>) {
        self.info = Some(Info {
            text: message.into(),
            until: Instant::now() + INFO_FOR,
            undo_trash: None,
            undo_item: false,
        });
    }

    /// Hláška o odebrané položce seznamu v Nastavení s tlačítkem „Zpět“.
    pub(super) fn inform_removed_item(&mut self, message: String) {
        self.info = Some(Info {
            text: message,
            until: Instant::now() + INFO_FOR * 2,
            undo_trash: None,
            undo_item: true,
        });
    }

    /// Maže se přímo, bez koše (`[files] delete-to = "direct"`)?
    pub(crate) fn deletes_directly(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(crate::workspace::Workspace::deletes_directly)
    }

    /// Co udělá Enter v otevřeném dotazu (`None` = dotaz není, nebo má vlastní ovládání).
    pub(crate) fn prompt_enter(&self) -> Option<super::PromptEnter> {
        self.prompt.as_ref()?.enter(self.deletes_directly())
    }

    /// Hláška o smazání do koše s tlačítkem „Zpět“; vydrží déle než běžná informace. Při přímém
    /// mazání je to běžná informace bez „Zpět“, není odkud vracet.
    pub(crate) fn inform_trashed(&mut self, path: &str) {
        let message = format!("Smazáno: {path}");
        if self.deletes_directly() {
            self.inform(message);
        } else {
            self.info = Some(Info {
                text: message,
                until: Instant::now() + INFO_FOR * 2,
                undo_trash: Some(path.to_owned()),
                undo_item: false,
            });
        }
        // Otevřený pohled „Koš“ ukáže novou položku koše hned.
        self.refresh_open_deleted_view();
    }

    /// Vrátí z koše položku `path` smazanou naposledy („Zpět“ v hlášce, Ctrl+Z ve stromu).
    pub(super) fn undo_trash(&mut self, path: &str) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let vault = workspace.vault().clone();
        let item = samar_core::deleted::find(&vault, path);
        let result = match item {
            Some(item) => samar_core::deleted::restore(&vault, &item),
            None => Err(format!("„{path}“ už v koši není.")),
        };
        workspace.refresh_tree();
        self.refresh_open_deleted_view();
        match result {
            Ok(restored) => {
                self.inform(format!("Obnoveno: {restored}"));
                self.tree_cursor_to_restored(&restored);
            }
            Err(error) => {
                self.info = None;
                self.notice = Some(error);
            }
        }
    }

    /// Skryje informaci a potvrzení kopírování v Nastavení, kterým vypršel čas.
    pub(super) fn expire_info(&mut self, now: Instant) {
        if self.info.as_ref().is_some_and(|info| now >= info.until) {
            self.info = None;
        }
        if let Some(window) = &mut self.settings {
            window.copied.take_if(|(_, until)| now >= *until);
        }
    }

    /// Hlášky pro stavový řádek: informace (`fg`) a chyba (`error`) s tlačítkem ×.
    pub(crate) fn notice_items(&self) -> Vec<StatusItem<'_>> {
        let colors = &self.theme.colors;
        let mut items = Vec::new();
        if let Some(info) = &self.info {
            items.push(StatusItem::message(&info.text, style::color(colors.fg)));
            let undo = match &info.undo_trash {
                Some(path) => Some((
                    Message::UndoTrash(path.clone()),
                    "Vrátit z koše (Ctrl+Z ve stromu)",
                )),
                None => info
                    .undo_item
                    .then_some((Message::UndoListItem, UNDO_ITEM_TIP)),
            };
            if let Some((message, tip)) = undo {
                let theme = self.theme.clone();
                let label = "Zpět";
                let undo = button(
                    text(label)
                        .font(self.ui_font.font)
                        .size(self.theme.font.size),
                )
                .padding([0.0, UNDO_PAD])
                .on_press(message)
                .style(move |_, status| style::primary_button(&theme, status));
                items.push(StatusItem::Fixed {
                    element: self.with_tip(undo, tip.to_owned()),
                    label: label.to_owned(),
                    padding: 2.0 * UNDO_PAD,
                    yields: None,
                });
            }
        }
        if let Some(error) = &self.notice {
            items.push(StatusItem::Message {
                text: error.clone(),
                color: style::color(colors.error),
                close: true,
            });
        }
        items
    }

    /// Stav synchronizace ve stavovém řádku: vždy jeden řádek s krátkým textem; celý text a
    /// technický důvod jsou v bublině. Běžný stav je tlumený údaj, který hlášce ustoupí. Když
    /// něco čeká na potvrzení nebo se nepovedlo, zůstává vždy a je to odkaz: `on_press` otevře
    /// čekající dotaz, jinak Nastavení → Vaulty.
    pub(crate) fn sync_part(
        &self,
        state: super::sync::Status,
        on_press: Message,
    ) -> StatusItem<'_> {
        let colors = &self.theme.colors;
        let color = style::color(if state.bad {
            colors.error
        } else if state.asks || state.stays {
            colors.warning
        } else {
            colors.muted
        });
        let short = status_label(&state.label);
        let whole = short == state.full;
        let label = text(short.clone())
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .color(color)
            .wrapping(text::Wrapping::None);
        if !(state.bad || state.asks || state.stays) {
            // Běžný stav je jen údaj; podrobnosti (co se při konfliktu zahodilo) jsou v bublině.
            let element: Element<'_, Message> = match state.detail {
                Some(detail) => self.with_bubble(label, format!("{}\n{detail}", state.full), None),
                None if whole => label.into(),
                None => self.with_bubble(label, state.full, None),
            };
            return StatusItem::fixed(element, short, Some(Yields::Sync));
        }
        StatusItem::State {
            tip: state.tip(),
            label: short,
            color,
            on_press,
        }
    }

    /// Řádek údajů a hlášek na šířku, kterou dostane. Na úzkém displeji, kde bubliny nejsou, se
    /// hlášky ukážou celé a řádek se zalomí.
    pub(crate) fn status_line<'a>(
        &'a self,
        items: impl Fn() -> Vec<StatusItem<'a>> + 'a,
    ) -> Element<'a, Message> {
        if self.mobile.compact() {
            let items = items().into_iter().map(|item| self.status_item(item, None));
            return row(items).spacing(GAP).wrap().into();
        }
        responsive(move |room| {
            let items = self.fitted(items(), room.width);
            let items = items
                .into_iter()
                .map(|(item, shown)| self.status_item(item, Some(shown)));
            row(items).spacing(GAP).into()
        })
        .height(self.theme.font.size * 1.3)
        .into()
    }

    /// Které položky se vejdou do šířky `width`, a u hlášek text, který se z nich ukáže.
    fn fitted<'a>(
        &self,
        mut items: Vec<StatusItem<'a>>,
        width: f32,
    ) -> Vec<(StatusItem<'a>, String)> {
        let (font, size) = (self.ui_font.font, self.theme.font.size);
        // Měří se vždy: i bez hlášky se řádek do úzkého okna nemusí vejít a okraj okna by ořízl
        // právě stav synchronizace na konci.
        // Pevná šířka položky a šířka textu, který jde zkrátit.
        let mut widths: Vec<(f32, f32)> = items
            .iter()
            .map(|item| match item {
                StatusItem::Fixed { label, padding, .. } => {
                    (text_width(label, font, size) + padding, 0.0)
                }
                StatusItem::Message { text, close, .. } => {
                    let before = if *close {
                        text_width("×", font, size) + 3.0 * CLOSE_PAD
                    } else {
                        0.0
                    };
                    (before, text_width(sentence(text), font, size))
                }
                StatusItem::State { label, .. } => (0.0, text_width(label, font, size)),
            })
            .collect();
        let room = |widths: &[(f32, f32)]| {
            let gaps = GAP * widths.len().saturating_sub(1) as f32;
            width - gaps - widths.iter().map(|(fixed, _)| fixed).sum::<f32>()
        };
        while widths.iter().map(|(_, text)| text).sum::<f32>() > room(&widths) {
            let first = items
                .iter()
                .enumerate()
                .filter_map(|(index, item)| Some((item.yields()?, index)))
                .min();
            let Some((_, index)) = first else {
                break;
            };
            items.remove(index);
            widths.remove(index);
        }
        let wants: Vec<f32> = widths.iter().map(|(_, text)| *text).collect();
        let shares = share(&wants, room(&widths));
        items
            .into_iter()
            .zip(shares)
            .map(|(item, share)| {
                let shown = match &item {
                    StatusItem::Message { text, .. } => {
                        ellipsize(sentence(text), font, size, share)
                    }
                    StatusItem::State { label, .. } => {
                        whole_words(ellipsize(label, font, size, share), label)
                    }
                    StatusItem::Fixed { .. } => String::new(),
                };
                (item, shown)
            })
            .collect()
    }

    /// Prvek položky; `shown` je zkrácená hláška, `None` = celá bez bubliny.
    fn status_item<'a>(
        &'a self,
        item: StatusItem<'a>,
        shown: Option<String>,
    ) -> Element<'a, Message> {
        let (font, size) = (self.ui_font.font, self.theme.font.size);
        let (message, color, close) = match item {
            StatusItem::Fixed { element, .. } => return element,
            StatusItem::Message { text, color, close } => (text, color, close),
            StatusItem::State {
                label,
                color,
                tip,
                on_press,
            } => {
                let theme = self.theme.clone();
                let label = text(shown.unwrap_or(label))
                    .font(font)
                    .size(size)
                    .color(color)
                    .wrapping(text::Wrapping::None);
                let link = button(label)
                    .padding(0)
                    .on_press(on_press)
                    .style(move |_, status| style::flat_button(&theme, true, status));
                return self.with_bubble(link, tip, None);
            }
        };
        let line: Element<'a, Message> = match shown {
            Some(shown) => {
                let line = text(shown)
                    .font(font)
                    .size(size)
                    .color(color)
                    .wrapping(text::Wrapping::None);
                self.with_bubble(line, message, None)
            }
            None => text(message).font(font).size(size).color(color).into(),
        };
        if !close {
            return line;
        }
        let theme = self.theme.clone();
        let close = button(text("×").font(font).size(size))
            .padding([0.0, CLOSE_PAD])
            .on_press(Message::DismissNotice)
            .style(move |_, status| style::flat_button(&theme, true, status));
        // Křížek před textem: zůstane vidět, i když se dlouhý text do řádku nevejde.
        row![self.with_tip(close, "Zavřít hlášku".to_owned()), line]
            .spacing(CLOSE_PAD)
            .align_y(iced::Alignment::Center)
            .into()
    }
}

/// Spojí hlášky do jedné: nejdřív všechny věty (první řádky), pod ně podrobnosti.
pub(super) fn join_messages<'a>(messages: impl IntoIterator<Item = &'a str>) -> String {
    let mut sentences = Vec::new();
    let mut details = Vec::new();
    for message in messages {
        match message.split_once('\n') {
            Some((sentence, detail)) => {
                sentences.push(sentence);
                details.push(detail);
            }
            None => sentences.push(message),
        }
    }
    let mut joined = sentences.join(" ");
    for detail in details {
        joined.push('\n');
        joined.push_str(detail);
    }
    joined
}

/// Nejvýš tolik znaků stavu synchronizace se vejde do stavového řádku vedle ostatních údajů.
const STATUS_CHARS: usize = 60;

/// Stav synchronizace pro stavový řádek: první řádek textu, zkrácený výpustkou.
pub(crate) fn status_label(label: &str) -> String {
    let line = label.lines().next().unwrap_or_default();
    // Nikdy uprostřed slova: z „1 konflikt“ nesmí zbýt „1 konfli…“.
    whole_words(shorten(line, STATUS_CHARS), line)
}

/// Zkrátí text na `max` znaků s výpustkou.
pub(super) fn shorten(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_owned();
    }
    let mut short: String = line.chars().take(max.saturating_sub(1)).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_expires_but_an_error_stays_until_dismissed() {
        let mut app = crate::app::tests::app();
        app.inform("Exportováno");
        app.notice = Some("Uložení selhalo".into());
        let start = Instant::now();
        app.expire_info(start);
        assert!(app.info.is_some());
        let _ = app.update(Message::Tick(start + INFO_FOR + Duration::from_millis(1)));
        assert!(app.info.is_none());
        assert_eq!(app.notice.as_deref(), Some("Uložení selhalo"));
        let _ = app.update(Message::DismissNotice);
        assert!(app.notice.is_none());
    }

    #[test]
    fn joined_messages_start_with_sentences_and_keep_details_below() {
        assert_eq!(join_messages(["První.", "Druhá."]), "První. Druhá.");
        assert_eq!(
            join_messages(["První.\ncesta\nvýpis", "Druhá.", "Třetí.\njiný"]),
            "První. Druhá. Třetí.\ncesta\nvýpis\njiný"
        );
    }

    #[test]
    fn long_messages_are_shortened_to_one_line() {
        assert_eq!(shorten("krátká", 90), "krátká");
        let short = shorten(&"x".repeat(200), 90);
        assert_eq!(short.chars().count(), 90);
        assert!(short.ends_with('…'));
        // Stav synchronizace se zkracuje na celá slova, nikdy uprostřed slova.
        let long = "Úkoly 10:00: 2 konflikty, 12 nahráno, 13 změněno v kalendáři, 14 smazáno \
                    v kalendáři";
        let label = status_label(long);
        assert_eq!(label, "Úkoly 10:00: 2 konflikty, 12 nahráno, 13 změněno v…");
        assert_eq!(
            status_label("Sync 10:00: beze změn"),
            "Sync 10:00: beze změn"
        );
    }

    #[test]
    fn messages_share_the_room_and_short_ones_stay_whole() {
        assert_eq!(share(&[100.0, 50.0], 200.0), [100.0, 50.0]);
        assert_eq!(share(&[300.0, 50.0], 200.0), [150.0, 50.0]);
        assert_eq!(share(&[300.0, 50.0, 400.0], 250.0), [100.0, 50.0, 100.0]);
        assert_eq!(share(&[300.0], -5.0), [0.0]);
        assert!(share(&[], 10.0).is_empty());
    }

    #[test]
    fn quiet_items_make_room_before_a_message_is_shortened() {
        let app = crate::app::tests::app();
        let width = |label: &str| text_width(label, app.ui_font.font, app.theme.font.size);
        let message = "Rozšíření slova čeká na schválení\npodrobnosti";
        let items = || {
            let quiet = |label: &'static str, yields| StatusItem::fixed(text(label), label, yields);
            vec![
                quiet("Příkazy", None),
                quiet("120 slov", Some(Yields::Words)),
                quiet("Index: 3 poznámky", Some(Yields::Index)),
                StatusItem::message(message, Color::BLACK),
            ]
        };
        let fitted = |room: f32| -> Vec<String> {
            let shown = app.fitted(items(), room);
            shown
                .into_iter()
                .map(|(item, shown)| match item {
                    StatusItem::Fixed { label, .. } => label,
                    StatusItem::Message { text, .. } => {
                        // Bublina dostane celý text i s podrobnostmi.
                        assert_eq!(text, message);
                        shown
                    }
                    StatusItem::State { .. } => shown,
                })
                .collect()
        };
        let whole = sentence(message);
        let least = width("Příkazy") + GAP + width(whole) + 1.0;
        assert_eq!(
            fitted(2000.0),
            ["Příkazy", "120 slov", "Index: 3 poznámky", whole]
        );
        assert_eq!(
            fitted(least + GAP + width("120 slov")),
            ["Příkazy", "120 slov", whole]
        );
        assert_eq!(fitted(least), ["Příkazy", whole]);
        let short = fitted(least - 60.0);
        assert_eq!(short[0], "Příkazy");
        assert!(short[1].starts_with("Rozšíření slova") && short[1].ends_with('…'));
        assert!(width("Příkazy") + GAP + width(&short[1]) <= least - 60.0);
    }

    #[test]
    fn a_sync_state_stays_whole_in_a_narrow_window_even_without_a_message() {
        let app = crate::app::tests::app();
        let width = |label: &str| text_width(label, app.ui_font.font, app.theme.font.size);
        let (files, tasks) = (
            "Sync: 5 smazání čeká na potvrzení",
            "Úkoly: 1 smazání čeká na potvrzení",
        );
        let state = |label: &str| StatusItem::State {
            label: label.to_owned(),
            color: Color::BLACK,
            tip: String::new(),
            on_press: Message::SyncAsk,
        };
        let items = |both: bool| {
            let quiet = |label: &'static str, yields| StatusItem::fixed(text(label), label, yields);
            let mut items = vec![
                quiet("Příkazy", None),
                quiet("Index: 3 poznámky", Some(Yields::Index)),
                quiet("120 slov", Some(Yields::Words)),
                quiet("Ř 1, Sl 1", Some(Yields::Cursor)),
                state(files),
            ];
            if both {
                items.push(state(tasks));
            }
            items
        };
        let fitted = |both: bool, room: f32| -> Vec<String> {
            app.fitted(items(both), room)
                .into_iter()
                .map(|(item, shown)| match item {
                    StatusItem::Fixed { label, .. } => label,
                    _ => shown,
                })
                .collect()
        };
        // Dost místa: všechno.
        assert_eq!(fitted(false, 2000.0).len(), 5);
        // Úzké okno bez hlášky: vedlejší údaje zmizí v pořadí důležitosti, stav zůstane celý.
        let least = width("Příkazy") + GAP + width(files) + 1.0;
        assert_eq!(
            fitted(false, least + GAP + width("Ř 1, Sl 1")),
            ["Příkazy", "Ř 1, Sl 1", files]
        );
        assert_eq!(fitted(false, least), ["Příkazy", files]);
        // Oba stavy vedle sebe se do běžného okna vejdou celé.
        let both = fitted(true, 900.0);
        assert_eq!(both[both.len() - 2..], [files, tasks]);
        // Když nestačí ani skrytí ostatních, stav se zkrátí výpustkou na celá slova.
        let short = fitted(false, least - 40.0);
        assert_eq!(short[0], "Příkazy");
        assert!(short[1].ends_with('…') && short[1].starts_with("Sync: 5"));
        let kept = short[1].trim_end_matches('…');
        assert!(
            files[kept.len()..].starts_with(' '),
            "řez uprostřed slova: {short:?}"
        );
        assert!(width("Příkazy") + GAP + width(&short[1]) <= least - 40.0);
    }

    #[test]
    fn a_shortened_state_ends_with_a_whole_word() {
        let full = "Sync: 5 smazání čeká na potvrzení";
        assert_eq!(whole_words(full.to_owned(), full), full);
        assert_eq!(
            whole_words("Sync: 5 smazání čeká na potv…".to_owned(), full),
            "Sync: 5 smazání čeká na…"
        );
        assert_eq!(
            whole_words("Sync: 5 smazání čeká…".to_owned(), full),
            "Sync: 5 smazání čeká…"
        );
        assert_eq!(whole_words("Syn…".to_owned(), full), "Syn…");
    }
}
