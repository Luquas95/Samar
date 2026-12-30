//! Kontrola bublin (ADR 0056, #298): každý ovládací prvek s ikonou bez popisku má bublinu
//! s popisem. Rozhraní se postaví v několika stavech přes `iced_test::Simulator` a projde se
//! strom prvků: každá ikona ovládacího prvku (`icons::glyph`, značka `ICON_ID`) a každé
//! tlačítko jen se symbolem (×, ▲, +…) musí ležet uvnitř prvku s bublinou (značka
//! `BUBBLE_ID`). Ozdobné ikony vedle viditelného popisku se kreslí přes `icons::decor`.
//! Ovládací prvek každé volby v Nastavení (značka `OPTION_CONTROL`: přepínač, segmenty,
//! výběr, krokování, barevné tečky, pole) musí mít bublinu také, i když má text.

use std::sync::{Arc, Mutex};

use iced::widget::Id;
use iced::{Rectangle, Settings, Size};
use iced_test::Simulator;
use iced_test::selector::{Candidate, Target};

use samar_core::dashboard::KINDS;
use samar_core::settings::{Kind, Value};

use super::home::HomeMessage;
use super::keyring::SecretState;
use super::settings::{SAMAR_SECTIONS, Scope, SettingsMessage};
use super::settings_view::OPTION_CONTROL;
use super::tests::{app, vault_dir};
use super::vaults::{FormEdit, VaultsMessage};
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
    /// Ovládací prvek volby v Nastavení.
    Control(Rectangle),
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
    let control = Id::new(OPTION_CONTROL);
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
                Candidate::Container {
                    id: Some(id),
                    bounds,
                    ..
                } if *id == control => Some(Seen::Control(bounds)),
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
    // Ovládací prvek volby má bublinu kolem sebe, nebo (segmenty, krokování) uvnitř.
    let tipped = |r: &Rectangle| {
        covered(r)
            || bubbles.iter().any(|b| {
                b.x >= r.x - 0.5
                    && b.y >= r.y - 0.5
                    && b.x + b.width <= r.x + r.width + 0.5
                    && b.y + b.height <= r.y + r.height + 0.5
            })
    };
    seen.iter()
        .filter_map(|s| match s {
            Seen::Icon(r) if !covered(r) => Some(format!("ikona na {:?}", (r.x, r.y))),
            Seen::Symbol(text, r) if !covered(r) => {
                Some(format!("symbol „{text}“ na {:?}", (r.x, r.y)))
            }
            Seen::Control(r) if !tipped(r) => {
                Some(format!("ovládací prvek volby na {:?}", (r.x, r.y)))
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
fn board_conflict_trash_and_dialogs_have_tips() {
    use super::tasks::TaskCommand;
    let board = "---\nkanban-plugin: board\n---\n\n## Hotovo\n\n- [ ] karta\n";
    let dir = vault_dir(&[("a.md", "text\n"), ("b.md", "B"), ("Deska.md", board)]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenNote("Deska.md".into()));
    assert_all_tipped(&app, "nástěnka");

    let _ = app.update(Message::OpenNote("a.md".into()));
    for message in [
        Message::TaskCommand(TaskCommand::Dialog),
        Message::OpenMetaEdit,
        Message::OpenVaultReplace(None),
    ] {
        let state = format!("{message:?}");
        let _ = app.update(message);
        assert!(app.dialog_on_top(), "{state}");
        assert_all_tipped(&app, &state);
        (app.task_dialog, app.meta_edit, app.prompt) = (None, None, None);
    }

    let edit = crate::editor_view::Action::Insert("moje ".into());
    let _ = app.update(Message::Editor(edit));
    std::fs::write(dir.path().join("a.md"), "cizí").expect("zápis");
    let _ = app.update(Message::SaveNow);
    assert!(app.conflict_bar().is_some());
    assert_all_tipped(&app, "konflikt s diskem");
    let _ = app.update(Message::Resolve(crate::workspace::Resolution::LoadFromDisk));

    let _ = app.update(Message::OpenDeletedView);
    assert_all_tipped(&app, "Koš");
}

#[test]
fn every_home_control_has_a_tip_also_in_edit_mode() {
    let dir = vault_dir(&[
        (
            "Základy.md",
            "# Základy\n\n## Oddíl\n\nText.\n\n- [ ] úkol\n",
        ),
        ("Odkaz.md", "Odkaz [[Základy]]"),
    ]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenHome);
    assert_all_tipped(&app, "Domů");
    let _ = app.update(Message::Home(HomeMessage::Edit(true)));
    assert_all_tipped(&app, "Domů v režimu úprav");
    // Každý druh widgetu na ploše, pak nastavení (ozubené kolo) každého z nich.
    for info in KINDS {
        let _ = app.update(Message::Home(HomeMessage::Add(info.kind)));
    }
    app.home.gear = None;
    assert_all_tipped(&app, "Domů se všemi widgety");
    for index in 0..app.home.dashboard.widgets.len() {
        let _ = app.update(Message::Home(HomeMessage::Gear(index)));
        let kind = app.home.dashboard.widgets[index].kind.clone();
        assert_all_tipped(&app, &format!("nastavení widgetu {kind}"));
        app.home.gear = None;
    }
    let _ = app.update(Message::Home(HomeMessage::Edit(false)));
    assert_all_tipped(&app, "Domů se všemi widgety mimo úpravy");
}

#[test]
fn every_settings_control_has_a_tip_in_every_section() {
    let dir = vault_dir(&[("a.md", "A")]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenSettings);
    // Změněná volba ukáže „Vrátit výchozí“; ten musí mít bublinu také.
    let changed = app
        .schema()
        .into_iter()
        .find(|s| s.section == "editor" && matches!(s.kind, Kind::Bool));
    if let Some(setting) = changed {
        let flipped = Value::Bool(setting.default != Value::Bool(true));
        let _ = app.update(Message::Settings(SettingsMessage::Set(
            setting.key,
            flipped,
        )));
    }
    let mut sections: Vec<&'static str> = SAMAR_SECTIONS.iter().map(|(id, ..)| *id).collect();
    // Oddíl modulu otevře jeho skupinu a modul rozbalí; na konci jsou rozbalené všechny.
    sections.extend(app.modules.manifests().map(|m| m.id));
    let mut controls = 0;
    for section in sections {
        let _ = app.update(Message::Settings(SettingsMessage::Section(section)));
        assert_all_tipped(&app, &format!("Nastavení → {section}"));
        controls += count_controls(&app);
    }
    // Kontrola opravdu prošla volby (značka obalu prvku se nevytratila).
    assert!(controls > 20, "{controls}");
    // Pohled „Všechny vaulty“ a stránka s vypnutými moduly.
    let _ = app.update(Message::Settings(SettingsMessage::Module(
        super::modules::GRAPH,
        false,
    )));
    let _ = app.update(Message::Settings(SettingsMessage::Scope(Scope::Global)));
    for page in app.nav_order() {
        let _ = app.update(Message::Settings(SettingsMessage::Section(page)));
        assert_all_tipped(&app, &format!("Nastavení všech vaultů → {page}"));
    }
    // Pohled jiného vaultu, než je otevřený.
    let other = tempfile::tempdir().expect("dočasná složka");
    let scope = Scope::Other(other.path().to_owned());
    let _ = app.update(Message::Settings(SettingsMessage::Scope(scope.clone())));
    for page in app.nav_order() {
        let _ = app.update(Message::Settings(SettingsMessage::Section(page)));
        assert_all_tipped(&app, &format!("Nastavení jiného vaultu → {page}"));
    }
    assert_eq!(app.settings.as_ref().map(|w| w.scope.clone()), Some(scope));
    // Stránka Vaulty s rozbaleným formulářem i s heslem k šifrování.
    let vault = std::fs::canonicalize(dir.path()).expect("cesta vaultu");
    for message in [
        VaultsMessage::Connect(vault),
        VaultsMessage::Edit(FormEdit::Encrypt(true)),
    ] {
        let _ = app.update(Message::Settings(SettingsMessage::Section("vaults")));
        let _ = app.update(Message::Settings(SettingsMessage::Vaults(message)));
        assert_all_tipped(&app, "Nastavení → Vaulty s formulářem");
    }
    assert_eq!(count_controls(&app), 8);
    // Chyba u pole a dotaz na neuložené připojení.
    let _ = app.update(Message::Settings(SettingsMessage::Vaults(
        VaultsMessage::Save,
    )));
    assert_all_tipped(&app, "Nastavení → Vaulty s chybou pole");
    let _ = app.update(Message::Settings(SettingsMessage::Close));
    assert!(
        app.prompt.is_some(),
        "rozepsaný formulář se jen tak nezavře"
    );
    assert_all_tipped(&app, "dotaz na neuložené připojení");
    let _ = app.update(Message::PromptCancel);
    for query in ["barva", "graf", "hledat", "podle složky", "nic takového"] {
        let _ = app.update(Message::Settings(SettingsMessage::Search(query.into())));
        assert_all_tipped(&app, &format!("hledání „{query}“ v Nastavení"));
    }
}

/// Formuláře seznamů: položky, rozbalená pole, chyby, nová položka, text TOML i hlášky.
#[test]
fn every_list_form_has_tips() {
    use super::list_form::{ListMessage, fields};
    let config = "[[editor.rule]]\nfolder = \"A\"\nmode = \"reading\"\nmoje = 1\n[[editor.rule]]\npattern = \"x\"\nmode = \"?\"\n\
        [[tasks.status]]\nsymbol = \"/\"\n[[tasks.status]]\nsymbol = 1\n\
        [[templates.rule]]\nfolder = \"A\"\ntemplate = \"T\"\n\
        [[toolbar.item]]\nlabel = \"a\"\ninsert = \"x\"\n[[toolbar.item]]\nlabel = \"b\"\nopen = \"a\"\n\
        [extensions.a]\nread = true\n";
    let dir = vault_dir(&[("a.md", "A"), (".samar/config.toml", config)]);
    let folder = dir.path().join(".samar/extensions");
    std::fs::create_dir_all(&folder).expect("složka");
    std::fs::write(folder.join("a.wasm"), super::extensions::example()).expect("zápis");
    // Poškozený soubor s položkou i bez ní.
    std::fs::write(folder.join("b.wasm"), "x").expect("zápis");
    std::fs::write(folder.join("c.wasm"), "x").expect("zápis");
    let shared = dir.path().join("global.toml");
    std::fs::write(&shared, format!("{config}[extensions.b]\nread = true\n")).expect("zápis");
    let mut app = app();
    app.global_config = Some(shared);
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenSettings);
    let blocks = super::settings::BLOCKS;
    // Dotaz na schválení rozšíření, se zkrácenými i celými otisky.
    let _ = app.update(Message::Settings(SettingsMessage::Scope(Scope::Global)));
    for message in [
        ListMessage::Toggle(0),
        ListMessage::FillHash,
        ListMessage::FullHash,
    ] {
        let _ = app.update(Message::Settings(SettingsMessage::List(
            "extensions",
            message,
        )));
    }
    assert!(matches!(
        app.prompt,
        Some(super::Prompt::ApproveExtension(_))
    ));
    assert_all_tipped(&app, "dotaz na schválení rozšíření");
    let _ = app.update(Message::PromptCancel);
    for scope in [Scope::Vault, Scope::Global] {
        let _ = app.update(Message::Settings(SettingsMessage::Scope(scope.clone())));
        for block in blocks {
            let key = block.key;
            let _ = app.update(Message::Settings(SettingsMessage::Section(block.section)));
            let send = |app: &mut Samar, message: ListMessage| {
                let state = format!("{key} {scope:?} {message:?}");
                let _ = app.update(Message::Settings(SettingsMessage::List(key, message)));
                assert_all_tipped(app, &state);
            };
            let base = count_controls(&app);
            send(&mut app, ListMessage::Toggle(0));
            assert!(count_controls(&app) > base, "{key}: pole nejsou vidět");
            send(&mut app, ListMessage::Toggle(0));
            send(&mut app, ListMessage::Toggle(1));
            send(&mut app, ListMessage::Discard);
            send(&mut app, ListMessage::Add);
            // Rozepsaná neplatná položka ukáže chyby u polí.
            let first = fields(key)[0].key;
            send(&mut app, ListMessage::Type(first, "x".into()));
            send(&mut app, ListMessage::Done);
            send(&mut app, ListMessage::Advanced);
            send(&mut app, ListMessage::Discard);
            send(&mut app, ListMessage::Advanced);
            send(&mut app, ListMessage::Remove(0));
            assert!(app.info.as_ref().is_some_and(|info| info.undo_item));
            send(&mut app, ListMessage::Reset);
            app.prompt = None;
        }
    }
}

#[cfg(unix)]
#[test]
fn keyring_questions_and_the_left_password_have_tips() {
    let dir = tempfile::tempdir().expect("dočasná složka");
    let vault = std::fs::canonicalize(dir.path()).expect("cesta vaultu");
    let mut app = app();
    let _ = app.update(Message::OpenVault(vault.clone()));
    let _ = app.update(Message::OpenSettings);
    let _ = app.update(Message::Settings(SettingsMessage::Section("vaults")));
    let toggle = super::modules::ModuleToggle {
        id: super::modules::JIRA,
        enable: true,
    };
    let _ = app.update(Message::ToggleModule(toggle));
    // Odkazy u tajné volby a hláška ve stavovém řádku dialogu.
    let _ = app.update(Message::Settings(SettingsMessage::Section(
        super::modules::JIRA,
    )));
    for state in [
        SecretState::Saved,
        SecretState::Unknown(crate::secrets::LOCKED.to_owned()),
        SecretState::Unknown("x".to_owned()),
    ] {
        if let Some(window) = &mut app.settings {
            window.secrets.insert("jira.token", state);
        }
        app.notice = Some("dlouhá hláška ".repeat(40));
        assert_all_tipped(&app, "Nastavení → tajná volba");
    }
    app.ask_over_settings(super::Prompt::ConfirmDeleteOption { key: "jira.token" });
    assert_all_tipped(&app, "dotaz na smazání tajné volby");
    app.prompt = None;
    let _ = app.update(Message::Settings(SettingsMessage::Section("vaults")));
    for locked in [true, false] {
        app.leftover_add(
            &vault,
            &["sync.password@00".to_owned()],
            Some(if locked { crate::secrets::LOCKED } else { "x" }),
        );
        assert_all_tipped(&app, "Nastavení → Vaulty se zbylým heslem");
        let path = vault.clone();
        for prompt in [
            super::Prompt::PlainOption {
                key: "jira.token",
                locked,
            },
            super::Prompt::PlainPassword { path, locked },
        ] {
            app.ask_over_settings(prompt);
            assert_all_tipped(&app, "dotaz na čitelné uložení");
            app.prompt = None;
        }
    }
}

/// Počet ovládacích prvků voleb na obrazovce.
fn count_controls(app: &Samar) -> usize {
    let count = Arc::new(Mutex::new(0usize));
    let control = Id::new(OPTION_CONTROL);
    {
        let count = Arc::clone(&count);
        let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
        let _ = ui.find(move |candidate: Candidate<'_>| -> Option<Target> {
            if matches!(candidate, Candidate::Container { id: Some(id), .. } if *id == control) {
                *count
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
            }
            None
        });
    }
    let total = count
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *total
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
    // Ovládací prvek volby bez bubliny se najde, s bublinou ne.
    let bare_control = iced::widget::container(iced::widget::button(iced::widget::text("Zapnout")))
        .id(Id::new(OPTION_CONTROL))
        .into();
    assert_eq!(missing_in(bare_control).len(), 1);
    let tipped_control = iced::widget::container(app.with_tip(
        iced::widget::button(iced::widget::text("Zapnout")),
        "Zapnout volbu".to_owned(),
    ))
    .id(Id::new(OPTION_CONTROL))
    .into();
    assert!(missing_in(tipped_control).is_empty());
    assert!(symbol_only("×") && symbol_only("▲") && symbol_only("+"));
    assert!(!symbol_only("Aa") && !symbol_only("·") && !symbol_only("Koš"));
}
