//! Kontrola bublin (ADR 0056, #298): každý ovládací prvek s ikonou bez popisku má bublinu
//! s popisem. Rozhraní se postaví v několika stavech přes `iced_test::Simulator` a projde se
//! strom prvků: každá ikona ovládacího prvku (`icons::glyph`, značka `ICON_ID`) a každé
//! tlačítko jen se symbolem (×, ▲, +…) musí ležet uvnitř prvku s bublinou (značka
//! `BUBBLE_ID`). Ozdobné ikony vedle viditelného popisku se kreslí přes `icons::decor`.

use std::sync::{Arc, Mutex};

use iced::widget::Id;
use iced::{Rectangle, Settings, Size};
use iced_test::Simulator;
use iced_test::selector::{Candidate, Target};

use super::tests::{app, vault_dir};
use super::{Message, Samar, palette};
use crate::bubble::BUBBLE_ID;
use crate::icons::ICON_ID;

const WINDOW: Size = Size::new(1400.0, 900.0);

/// Co se ve stromu prvků našlo.
#[derive(Debug, Clone)]
enum Seen {
    Bubble(Rectangle),
    Icon(Rectangle),
    /// Text jen ze symbolů (ikona napsaná znakem).
    Symbol(String, Rectangle),
}

/// Je text jen symbolem (žádné písmeno ani číslice), tedy ikonou bez popisku?
fn symbol_only(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.chars().count() <= 3
        && !text.chars().any(char::is_alphanumeric)
        // Oddělovače a interpunkce v textu nejsou ovládací prvky.
        && !text.chars().all(|c| matches!(c, '·' | '/' | '|' | '—' | '–' | ':' | ',' | '.' | '…' | '•' | '›' | '-' | '(' | ')'))
}

/// Projde rozhraní v aktuálním stavu a vrátí ikony a symboly mimo bubliny.
fn missing_tips(app: &Samar) -> Vec<String> {
    missing_in(app.view())
}

/// Ikony a symboly mimo bubliny v prvku `element`.
fn missing_in(element: iced::Element<'_, Message>) -> Vec<String> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let bubble = Id::new(BUBBLE_ID);
    let icon = Id::new(ICON_ID);
    {
        let seen = Arc::clone(&seen);
        let mut ui = Simulator::with_size(Settings::default(), WINDOW, element);
        let _ = ui.find(move |candidate: Candidate<'_>| -> Option<Target> {
            let found = match candidate {
                Candidate::Container {
                    id: Some(id),
                    bounds,
                    ..
                } if *id == bubble => Some(Seen::Bubble(bounds)),
                Candidate::Container {
                    id: Some(id),
                    bounds,
                    ..
                } if *id == icon => Some(Seen::Icon(bounds)),
                Candidate::Text {
                    content, bounds, ..
                } if symbol_only(content) => Some(Seen::Symbol(content.to_owned(), bounds)),
                _ => None,
            };
            if let Some(found) = found {
                seen.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(found);
            }
            None
        });
    }
    let seen = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let bubbles: Vec<Rectangle> = seen
        .iter()
        .filter_map(|s| match s {
            Seen::Bubble(bounds) => Some(*bounds),
            _ => None,
        })
        .collect();
    let covered = |r: &Rectangle| {
        bubbles.iter().any(|b| {
            r.x >= b.x - 0.5
                && r.y >= b.y - 0.5
                && r.x + r.width <= b.x + b.width + 0.5
                && r.y + r.height <= b.y + b.height + 0.5
        })
    };
    seen.iter()
        .filter_map(|s| match s {
            Seen::Icon(r) if !covered(r) => Some(format!("ikona na {:?}", (r.x, r.y))),
            Seen::Symbol(text, r) if !covered(r) => {
                Some(format!("symbol „{text}“ na {:?}", (r.x, r.y)))
            }
            _ => None,
        })
        .collect()
}

fn assert_all_tipped(app: &Samar, state: &str) {
    let missing = missing_tips(app);
    assert!(
        missing.is_empty(),
        "{state}: ovládací prvky bez bubliny: {missing:?}"
    );
}

#[test]
fn every_icon_control_has_a_tip() {
    let dir = vault_dir(&[
        (
            "Základy.md",
            "# Základy\n\nText s [[Odkaz]] a #tag.\n\n- [ ] úkol\n",
        ),
        ("Projekty/Samar.md", "# Samar\n\n[[Základy]]\n"),
        ("Odkaz.md", "Odkaz"),
    ]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    assert_all_tipped(&app, "Domů");

    let _ = app.update(Message::OpenNote("Základy.md".into()));
    assert_all_tipped(&app, "poznámka");

    let _ = app.update(Message::OpenFind { replace: true });
    assert_all_tipped(&app, "hledat a nahradit");

    let _ = app.update(Message::OpenOverlay(palette::OverlayKind::Search));
    assert_all_tipped(&app, "hledání v panelu");

    let _ = app.update(Message::OpenOverlay(palette::OverlayKind::Palette));
    assert_all_tipped(&app, "paleta příkazů");

    let _ = app.update(Message::OverlayClose);
    let _ = app.update(Message::ContextMenu("Základy.md".into()));
    assert_all_tipped(&app, "nabídka stromu");
    let _ = app.update(Message::CloseMenu);

    let _ = app.update(Message::OpenSettings);
    assert_all_tipped(&app, "Nastavení");
}

#[test]
fn the_audit_catches_an_icon_without_a_tip() {
    // Kontrola sama: ikona bez bubliny se najde, ikona v bublině ani ozdobná ne.
    let app = app();
    let glyph = || crate::icons::glyph(crate::icons::Icon::Close, iced::Color::WHITE, 12.0);
    let bare = iced::widget::button(glyph()).into();
    assert_eq!(missing_in(bare).len(), 1);
    let symbol = iced::widget::button(iced::widget::text("×")).into();
    assert_eq!(missing_in(symbol).len(), 1);
    let tipped = app.with_tip(iced::widget::button(glyph()), "Zavřít".to_owned());
    assert!(missing_in(tipped).is_empty());
    let decor = iced::widget::row![
        crate::icons::decor(crate::icons::Icon::Note, iced::Color::WHITE, 12.0),
        iced::widget::text("Poznámka"),
    ]
    .into();
    assert!(missing_in(decor).is_empty());
    assert!(symbol_only("×") && symbol_only("▲") && symbol_only("+"));
    assert!(!symbol_only("Aa") && !symbol_only("·") && !symbol_only("Koš"));
}
