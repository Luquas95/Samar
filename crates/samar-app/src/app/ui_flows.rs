//! Testy základních toků přes rozhraní (#230): klikání a psaní jde přes `iced_test::Simulator`
//! nad skutečným `view()`, zprávy, které rozhraní vydá, zpracuje `update` jako v okně. Klávesové
//! zkratky okna (předplatné klávesnice) simulátor nevidí, ty se posílají jako zprávy.

use std::fs;
use std::time::{Duration, Instant};

use iced::{Point, Settings, Size};
use iced_test::Simulator;
use iced_test::selector::{Candidate, Target};

use super::settings::SettingsMessage;
use super::tests::{app, vault_dir};
use super::{Message, Samar};
use crate::editor_view::Action;

const WINDOW: Size = Size::new(1280.0, 900.0);

/// Postaví rozhraní z aktuálního stavu, provede v něm `act` a vydané zprávy předá `update`.
fn with_ui(app: &mut Samar, act: impl FnOnce(&mut Simulator<'_, Message>)) {
    let messages: Vec<Message> = {
        let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
        act(&mut ui);
        ui.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
}

/// Text `label` bez okrajových mezer (strom odsazuje názvy mezerami).
fn text(label: &str) -> impl FnMut(Candidate<'_>) -> Option<Target> + Send + '_ {
    move |candidate| match candidate {
        Candidate::Text { content, .. } if content.trim() == label => Some(Target::from(candidate)),
        _ => None,
    }
}

/// Klik na text `label` (tlačítko, položka stromu, popisek).
fn click(app: &mut Samar, label: &str) {
    with_ui(app, |ui| {
        let target = ui
            .find(text(label))
            .unwrap_or_else(|error| panic!("{label:?} v okně není: {error:?}"));
        let Some(bounds) = target.visible_bounds() else {
            panic!("{label:?} není vidět");
        };
        // Najetí (strom reaguje na vstup ukazatele), pak stisk a uvolnění.
        let position = bounds.center();
        ui.point_at(position);
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position,
        })]);
        let _ = ui.simulate(iced_test::simulator::click());
    });
    // Uvolnění tlačítka hlásí okno přes předplatné, ne widget.
    let _ = app.update(Message::PointerReleased);
}

/// Je text `label` v okně vidět?
fn shows(app: &Samar, label: &str) -> bool {
    let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
    ui.find(text(label)).is_ok()
}

/// Klik do editoru na bod (v okně) a napsání `text` v témže snímku, ať editor drží fokus.
fn type_into_editor(app: &mut Samar, at: Point, text: &str) {
    // Klik a psaní zvlášť: klik do editoru mu teprve vrátí klávesnici (po kliknutí do stromu
    // ji má strom, UX-04), a to až po zpracování zprávy kliku.
    with_ui(app, |ui| {
        ui.point_at(at);
        let _ = ui.simulate(iced_test::simulator::click());
    });
    with_ui(app, |ui| {
        ui.point_at(at);
        let _ = ui.typewrite(text);
    });
}

/// Otevře vault a přes strom poznámku `label` (název bez přípony, jak ho strom ukazuje).
fn open_vault_and_note(files: &[(&str, &str)], label: &str) -> (tempfile::TempDir, Samar) {
    let dir = vault_dir(files);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    click(&mut app, label);
    // Okno posílá rozměr editoru při překreslení, simulátor ne.
    let _ = app.update(Message::Editor(Action::Resize(Size::new(900.0, 800.0))));
    (dir, app)
}

/// Uplynutí odpočtu automatického uložení.
fn let_autosave_run(app: &mut Samar) {
    let _ = app.update(Message::Tick(Instant::now() + Duration::from_secs(10)));
}

#[test]
fn opening_a_note_from_the_tree_puts_the_cursor_at_the_start() {
    let (_dir, app) = open_vault_and_note(
        &[("Úvod.md", "# Úvod\n\nPrvní odstavec.\n"), ("Jiná.md", "x")],
        "Úvod",
    );
    assert_eq!(app.editor.editor().text(), "# Úvod\n\nPrvní odstavec.\n");
    let cursor = app.editor.editor().cursor();
    assert_eq!((cursor.line, cursor.column), (0, 0));
    // Tab s názvem poznámky je vidět.
    assert!(shows(&app, "Úvod"));
}

#[test]
fn typing_in_the_editor_is_saved_to_disk() {
    let (dir, mut app) = open_vault_and_note(&[("Deník.md", "")], "Deník");
    type_into_editor(&mut app, Point::new(700.0, 120.0), "Ahoj světe");
    assert_eq!(app.editor.editor().text(), "Ahoj světe");
    let_autosave_run(&mut app);
    assert_eq!(
        fs::read_to_string(dir.path().join("Deník.md")).unwrap(),
        "Ahoj světe"
    );
}

#[test]
fn switching_tabs_keeps_cursor_and_undo_of_each_tab() {
    let (_dir, mut app) =
        open_vault_and_note(&[("Alfa.md", "alfa\n"), ("Beta.md", "beta\n")], "Alfa");
    let _ = app.update(Message::Editor(Action::GotoLine(1)));
    let _ = app.update(Message::OpenInNewTab("Beta.md".into()));
    let _ = app.update(Message::Editor(Action::Resize(Size::new(900.0, 800.0))));
    type_into_editor(&mut app, Point::new(700.0, 120.0), "x");
    assert!(app.editor.editor().text().contains('x'));
    let beta = app.editor.editor().text();

    let _ = app.update(Message::ActivateTab(0));
    assert_eq!(app.editor.editor().text(), "alfa\n");
    assert_eq!(app.editor.editor().cursor().line, 1);
    let _ = app.update(Message::ActivateTab(1));
    assert_eq!(app.editor.editor().text(), beta);
    // Undo tabu Beta přežilo přepnutí.
    let _ = app.update(Message::Editor(Action::Undo));
    assert_eq!(app.editor.editor().text(), "beta\n");
}

#[test]
fn new_note_rename_with_links_and_delete() {
    let (dir, mut app) = open_vault_and_note(&[("Odkazy.md", "viz [[Nápad]]\n")], "Odkazy");
    // Ctrl+N: dialog uprostřed okna, potvrzení tlačítkem OK.
    let _ = app.update(Message::NewEntry(true));
    let _ = app.update(Message::PromptInput("Nápad".into()));
    click(&mut app, "OK");
    assert!(dir.path().join("Nápad.md").is_file());
    assert!(shows(&app, "Nápad"));

    // Přejmenování z menu stromu; odkaz v jiné poznámce se přepíše po potvrzení náhledu.
    let _ = app.update(Message::ContextMenu("Nápad.md".into()));
    click(&mut app, "Přejmenovat (F2)");
    let _ = app.update(Message::PromptInput("Plán".into()));
    click(&mut app, "OK");
    click(&mut app, "Provést (Enter)");
    assert!(dir.path().join("Plán.md").is_file());
    assert!(!dir.path().join("Nápad.md").exists());
    assert_eq!(
        fs::read_to_string(dir.path().join("Odkazy.md")).unwrap(),
        "viz [[Plán]]\n"
    );

    let _ = app.update(Message::ContextMenu("Plán.md".into()));
    click(&mut app, "Smazat (do koše) (Delete)");
    click(&mut app, "Smazat (Enter)");
    assert!(!dir.path().join("Plán.md").exists());
    assert!(!shows(&app, "Plán"));
}

#[test]
fn palette_search_and_a_setting_written_to_config() {
    let (dir, mut app) = open_vault_and_note(&[("a.md", "slovo\n"), ("b.md", "jiné\n")], "a");
    // Paleta z tlačítka „Příkazy“ ve stavovém řádku, výběr položky klikem.
    click(&mut app, "Příkazy");
    assert!(app.overlay.is_some());
    let _ = app.update(Message::OverlayInput("nastavení".into()));
    // „Nastavení“ je i dole v levém panelu (pod paletou); klikne se na položku palety.
    let _ = app.update(Message::ToggleSidePanel(super::Area::LeftPanel));
    click(&mut app, "Nastavení");
    assert!(app.settings.is_some());

    // Se skrytým panelem nemá Nastavení navigaci, jen tlačítko, které panel ukáže (#306).
    if !app.side_panel_shown(super::Area::LeftPanel) {
        assert!(!shows(&app, "Plocha Domů"));
        let _ = app.update(Message::ToggleSidePanel(super::Area::LeftPanel));
    }
    assert!(shows(&app, "Plocha Domů"));

    // Přepínač volby (vpravo v jejím řádku) se zapíše do konfigurace vaultu.
    click(&mut app, "Úkoly");
    with_ui(&mut app, |ui| {
        let description = "Při dokončení úkolu doplnit ✅ s dnešním datem.";
        let found = ui.find(text(description)).expect("popis volby v Nastavení");
        let bounds = found.visible_bounds().expect("viditelný popis");
        // Sloupec voleb (i s okraji 32 px) začíná za navigací a je nejvýš 820 px široký;
        // přepínač je u pravého okraje obsahu, svisle uprostřed řádku.
        let nav = bounds.x - 32.0;
        let right = nav + (WINDOW.width - nav).min(820.0) - 32.0;
        ui.point_at(Point::new(right - 17.0, bounds.y + 2.0));
        let _ = ui.simulate(iced_test::simulator::click());
    });
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap_or_default();
    assert!(config.contains("done-date = false"), "{config}");
}

#[test]
fn quick_switcher_finds_a_note_by_name_and_opens_it() {
    let (_dir, mut app) = open_vault_and_note(
        &[
            ("a.md", "obyčejný text\n"),
            ("Recepty/Polévka.md", "bramborová\n"),
        ],
        "a",
    );
    // Ctrl+O; fulltext jde přes indexer na pozadí, který v testu neběží.
    let _ = app.update(Message::OpenOverlay(super::palette::OverlayKind::Switcher));
    let _ = app.update(Message::OverlayInput("pol".into()));
    // Nalezená část názvu je zvýrazněná zvlášť; klik na složku v témže řádku.
    click(&mut app, "Recepty/");
    assert_eq!(app.editor.editor().text(), "bramborová\n");
}

#[test]
fn the_line_numbers_setting_adds_a_gutter_and_is_written_to_config() {
    let (dir, mut app) = open_vault_and_note(&[("a.md", "první\ndruhý\n")], "a");
    assert!(!app.line_numbers);
    let _ = app.update(Message::OpenSettings);
    let _ = app.update(Message::Settings(SettingsMessage::Set(
        "editor.line-numbers",
        samar_core::settings::Value::Bool(true),
    )));
    assert!(app.line_numbers);
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(config.contains("line-numbers = true"), "{config}");
    // Rozhraní s čísly řádků se postaví a psaní do editoru dál funguje.
    let _ = app.update(Message::Settings(SettingsMessage::Close));
    type_into_editor(&mut app, Point::new(700.0, 120.0), "x");
    assert!(app.editor.editor().text().contains('x'));
}

#[test]
fn an_empty_home_offers_what_to_do() {
    let dir = vault_dir(&[("a.md", "x")]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    // Domů bez nedávných poznámek nabídne akce se zkratkami (UX-03).
    assert!(shows(&app, "Nová poznámka (Ctrl+N)"));
    assert!(shows(&app, "Otevřít poznámku (Ctrl+O)"));
    click(&mut app, "Otevřít poznámku (Ctrl+O)");
    assert!(app.overlay.is_some());
}

#[test]
fn ufo_illustrations_never_hide_content_in_a_small_window() {
    let names: Vec<String> = (0..30).map(|i| format!("p{i:02}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x")).collect();
    let dir = vault_dir(&files);
    let mut app = app();
    app.theme = samar_theme::Theme::preset("ufo").unwrap_or_default();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    // Velké i malé okno: obsah domovského tabu a panelu je vidět, ilustrace se jen vynechají
    // (vejdou se jen do volného místa).
    for size in [WINDOW, Size::new(720.0, 420.0)] {
        let mut ui = Simulator::with_size(Settings::default(), size, app.view());
        for label in ["Domů", "Nová poznámka (Ctrl+N)", "Koš", "Nastavení", "p00"] {
            let target = ui
                .find(text(label))
                .unwrap_or_else(|error| panic!("{label:?} v okně {size:?} není: {error:?}"));
            assert!(target.visible_bounds().is_some(), "{label:?} v {size:?}");
        }
    }
}

/// Vault s otevřeným Nastavením v oddílu `section` (#306).
fn settings_in(section: &'static str) -> (tempfile::TempDir, Samar) {
    let dir = vault_dir(&[("a.md", "x")]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenSettings);
    let _ = app.update(Message::Settings(SettingsMessage::Section(section)));
    (dir, app)
}

#[test]
fn every_setting_has_a_row_in_its_settings_section() {
    use super::settings::{SAMAR_SECTIONS, core_schema};
    let (_dir, mut app) = settings_in("general");
    // Všechny moduly zapnuté: každá volba jádra i modulu musí mít řádek ve svém oddílu.
    let ids: Vec<&'static str> = app.modules.manifests().map(|m| m.id).collect();
    for id in ids {
        let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
            id,
            enable: true,
        }));
    }
    let schema: Vec<_> = core_schema()
        .into_iter()
        .chain(app.modules.all_settings().cloned())
        .collect();
    assert!(schema.len() > 60, "{}", schema.len());
    for setting in &schema {
        let section = setting.section;
        let in_nav = SAMAR_SECTIONS.iter().any(|(id, _, _)| *id == section)
            || app.nav_modules().iter().any(|(id, _)| *id == section);
        assert!(
            in_nav,
            "oddíl {section} volby {} není v navigaci",
            setting.key
        );
        let _ = app.update(Message::Settings(SettingsMessage::Section(section)));
        assert!(
            shows(&app, setting.label),
            "volba {} ({:?}) chybí v oddílu {section}",
            setting.key,
            setting.label
        );
    }
}

#[test]
fn search_finds_by_label_description_and_key_and_leads_to_the_setting() {
    let (_dir, mut app) = settings_in("general");
    let window = |app: &Samar| {
        let w = app.settings.as_ref().expect("Nastavení");
        (w.section, w.focus)
    };
    for (query, key, section) in [
        ("velikost písma", "theme.font.size", "appearance"),
        ("tabulátor", "editor.indent", "editor"),
        ("editor.line-width", "editor.line-width", "editor"),
    ] {
        let _ = app.update(Message::Settings(SettingsMessage::Search(query.into())));
        assert!(shows(&app, "Hledání"), "{query}");
        let _ = app.update(Message::Settings(SettingsMessage::SearchSubmit));
        assert_eq!(window(&app), (section, Some(key)), "{query}");
    }
    // Modul najde hledání podle názvu; Enter otevře jeho oddíl.
    let _ = app.update(Message::Settings(SettingsMessage::Search(
        "synchronizace".into(),
    )));
    let _ = app.update(Message::Settings(SettingsMessage::SearchSubmit));
    assert_eq!(window(&app).0, super::modules::SYNC);
}

#[test]
fn reset_returns_a_changed_setting_to_its_default() {
    let (dir, mut app) = settings_in("editor");
    assert!(!shows(&app, "Vrátit výchozí"));
    let _ = app.update(Message::Settings(SettingsMessage::Step("editor.indent", 1)));
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(config.contains("indent = 1"), "{config}");
    assert!(shows(&app, "Změněno oproti výchozí hodnotě."));
    click(&mut app, "Vrátit výchozí");
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(!config.contains("indent"), "{config}");
    assert!(!shows(&app, "Vrátit výchozí"));
}

#[test]
fn a_module_section_switches_the_module_and_counts_it() {
    let (_dir, mut app) = settings_in(super::modules::GRAPH);
    let total = app.modules.manifests().count();
    let on = |app: &Samar| {
        app.modules
            .manifests()
            .filter(|m| app.modules.is_enabled(m.id))
            .count()
    };
    let before = on(&app);
    assert!(shows(&app, &format!("MODULY · {before} Z {total} ZAPNUTO")));
    assert!(shows(&app, "Modul zapnutý"));
    let _ = app.update(Message::Settings(SettingsMessage::Module(
        super::modules::GRAPH,
        false,
    )));
    assert!(!app.module_on(super::modules::GRAPH));
    assert!(shows(&app, "Volby modulu se ukážou po jeho zapnutí."));
    assert!(shows(
        &app,
        &format!("MODULY · {} Z {total} ZAPNUTO", before - 1)
    ));
    // Přehled všech modulů má každý modul z registru.
    let _ = app.update(Message::Settings(SettingsMessage::Section("modules")));
    for name in ["Graf", "Kalendář", "Šablony"] {
        assert!(shows(&app, name), "{name}");
    }
}

#[test]
fn settings_arrows_move_between_sections() {
    let (_dir, mut app) = settings_in("general");
    let _ = app.update(Message::Settings(SettingsMessage::MoveSection(1)));
    assert_eq!(app.settings.as_ref().map(|w| w.section), Some("appearance"));
    let _ = app.update(Message::Settings(SettingsMessage::MoveSection(-1)));
    let _ = app.update(Message::Settings(SettingsMessage::MoveSection(-1)));
    assert_eq!(app.settings.as_ref().map(|w| w.section), Some("general"));
    assert!(app.settings_navigable());
}

#[test]
fn the_live_preview_yields_to_options_in_a_narrow_window() {
    let (_dir, app) = settings_in("appearance");
    assert!(app.settings.as_ref().is_some_and(|w| w.preview.is_some()));
    for (size, preview) in [
        (Size::new(1280.0, 900.0), true),
        (Size::new(900.0, 700.0), false),
        (Size::new(700.0, 600.0), false),
    ] {
        let mut ui = Simulator::with_size(Settings::default(), size, app.view());
        assert_eq!(
            ui.find(text("ŽIVÝ NÁHLED")).is_ok(),
            preview,
            "náhled v okně {size:?}"
        );
        // Názvy voleb ani nadpis se neořízly: jsou celé uvnitř okna.
        for label in ["Vzhled", "Velikost písma", "Barevné tagy", "Téma"] {
            let target = ui
                .find(text(label))
                .unwrap_or_else(|error| panic!("{label:?} v okně {size:?} není: {error:?}"));
            let bounds = target.bounds();
            assert!(
                bounds.x >= 0.0 && bounds.x + bounds.width <= size.width,
                "{label:?} v okně {size:?}: {bounds:?}"
            );
        }
    }
    // U oddílu bez vzhledu náhled není ani v širokém okně.
    let (_dir, app) = settings_in("files");
    let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
    assert!(ui.find(text("ŽIVÝ NÁHLED")).is_err());
}

#[test]
fn the_live_preview_follows_font_size_and_editor_mode() {
    let (_dir, mut app) = settings_in("appearance");
    let _ = app.update(Message::Settings(SettingsMessage::Step(
        "theme.font.size",
        3,
    )));
    let preview = app.settings.as_ref().and_then(|w| w.preview.as_ref());
    assert!(preview.is_some());
    assert!(shows(
        &app,
        "Písmo Figtree · 16 px · šířka řádku: celá šířka"
    ));
    let _ = app.update(Message::Settings(SettingsMessage::Set(
        "editor.mode",
        samar_core::settings::Value::Text("source".into()),
    )));
    let mode = app
        .settings
        .as_ref()
        .and_then(|w| w.preview.as_ref())
        .map(crate::editor_view::EditorState::mode);
    assert_eq!(mode, Some(samar_core::EditorMode::Source));
}
