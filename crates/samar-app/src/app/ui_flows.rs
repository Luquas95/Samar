//! Testy základních toků přes rozhraní (#230): klikání a psaní jde přes `iced_test::Simulator`
//! nad skutečným `view()`, zprávy, které rozhraní vydá, zpracuje `update` jako v okně. Klávesové
//! zkratky okna (předplatné klávesnice) simulátor nevidí, ty se posílají jako zprávy.

use std::fs;
use std::time::{Duration, Instant};

use iced::advanced::widget::operation::{Operation, Outcome};
use iced::keyboard::Modifiers;
use iced::keyboard::key::Named;
use iced::{Point, Settings, Size};
use iced_test::Simulator;
use iced_test::selector::{Candidate, Target};

use super::list_form::{ListMessage, item_field_id};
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
    let (dir, mut app) = open_vault_and_note(
        &[
            ("Odkazy.md", "viz [[Nápad]]\n"),
            (".samar/config.toml", "[files]\ndelete-to = \"vault\"\n"),
        ],
        "Odkazy",
    );
    // Ctrl+N: dialog uprostřed okna, potvrzení tlačítkem se slovesem akce.
    let _ = app.update(Message::NewEntry(true));
    let _ = app.update(Message::PromptInput("Nápad".into()));
    click(&mut app, "Vytvořit (Enter)");
    assert!(dir.path().join("Nápad.md").is_file());
    assert!(shows(&app, "Nápad"));

    // Přejmenování z menu stromu; odkaz v jiné poznámce se přepíše po potvrzení náhledu.
    let _ = app.update(Message::ContextMenu("Nápad.md".into()));
    click(&mut app, "Přejmenovat (F2)");
    let _ = app.update(Message::PromptInput("Plán".into()));
    click(&mut app, "Přejmenovat (Enter)");
    click(&mut app, "Provést (Enter)");
    assert!(dir.path().join("Plán.md").is_file());
    assert!(!dir.path().join("Nápad.md").exists());
    assert_eq!(
        fs::read_to_string(dir.path().join("Odkazy.md")).unwrap(),
        "viz [[Plán]]\n"
    );

    let _ = app.update(Message::ContextMenu("Plán.md".into()));
    click(&mut app, "Přesunout do koše (Delete)");
    assert!(app.prompt.is_none(), "do koše se maže bez dotazu");
    assert!(!dir.path().join("Plán.md").exists());
    assert!(!shows(&app, "Plán"));
}

#[test]
fn deleting_directly_has_its_own_texts_and_no_undo() {
    // Přímé mazání zapíná jen společné nastavení uživatele, ne soubor ve vaultu.
    let dir = vault_dir(&[("a.md", "A"), ("b.md", "B"), ("Složka/c.md", "C")]);
    let global = tempfile::tempdir().unwrap();
    let file = global.path().join("config.toml");
    fs::write(&file, "[files]\ndelete-to = \"direct\"\n").unwrap();
    let mut app = app();
    app.global_config = Some(file);
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    click(&mut app, "b");
    for (path, label) in [("a.md", "a"), ("Složka", "Složka")] {
        let _ = app.update(Message::ContextMenu(path.into()));
        assert!(!shows(&app, "Přesunout do koše (Delete)"));
        click(&mut app, "Smazat natrvalo (Delete)");
        assert!(shows(&app, &format!("Smazat „{path}“ natrvalo?")));
        assert!(shows(
            &app,
            "Položka zmizí natrvalo, bez koše a bez „Zpět“. Vrátit ji může jen server, pokud má vlastní koš."
        ));
        // Enter nevratné mazání zruší.
        assert!(shows(&app, "Zrušit (Enter)"));
        press(&mut app, enter(), false, false);
        assert!(app.prompt.is_none() && dir.path().join(path).exists());
        let _ = app.update(Message::ContextMenu(path.into()));
        click(&mut app, "Smazat natrvalo (Delete)");
        click(&mut app, "Smazat natrvalo");
        assert!(!dir.path().join(path).exists());
        assert!(!shows(&app, label));
        assert_eq!(app.message(), format!("Smazáno: {path}"));
        assert!(!shows(&app, "Zpět"));
    }
    assert!(!dir.path().join(".samar/trash").exists());
    assert!(dir.path().join("b.md").is_file());
}

#[test]
fn a_vault_alone_cannot_turn_on_direct_deleting() {
    let (_dir, mut app) = open_vault_and_note(
        &[
            ("a.md", "A"),
            ("b.md", "B"),
            (".samar/config.toml", "[files]\ndelete-to = \"direct\"\n"),
        ],
        "b",
    );
    assert!(!app.deletes_directly());
    let _ = app.update(Message::ContextMenu("a.md".into()));
    assert!(shows(&app, "Přesunout do koše (Delete)"));
}

#[test]
fn trashing_asks_only_for_a_folder_with_more_items_or_hidden_files() {
    let (dir, mut app) = open_vault_and_note(
        &[
            ("b.md", "B"),
            ("Jedna/a.md", "A"),
            ("Víc/a.md", "A"),
            ("Víc/b.md", "B"),
            ("Hloubka/x/a.md", "A"),
            ("Skryté/data.bin", "x"),
            (".samar/config.toml", "[files]\ndelete-to = \"vault\"\n"),
        ],
        "b",
    );
    for (path, asks) in [
        ("Jedna", false),
        ("Víc", true),
        ("Hloubka", true),
        ("Skryté", true),
    ] {
        let _ = app.update(Message::ContextMenu(path.into()));
        click(&mut app, "Přesunout do koše (Delete)");
        assert_eq!(app.prompt.is_some(), asks, "{path}");
        assert_eq!(dir.path().join(path).exists(), asks, "{path}");
        if asks {
            assert!(shows(&app, &format!("Přesunout „{path}“ do koše?")));
            click(&mut app, "Přesunout do koše (Enter)");
            assert!(!dir.path().join(path).exists(), "{path}");
        }
        assert_eq!(app.message(), format!("Smazáno: {path}"));
        assert!(shows(&app, "Zpět"));
    }
}

#[test]
fn the_bookmark_entry_says_what_it_will_do() {
    let (_dir, mut app) = open_vault_and_note(&[("a.md", "A"), ("b.md", "B")], "b");
    let _ = app.update(Message::ContextMenu("a.md".into()));
    click(&mut app, "Přidat záložku");
    let _ = app.update(Message::ContextMenu("a.md".into()));
    assert!(!shows(&app, "Přidat záložku"));
    click(&mut app, "Odebrat záložku");
    let _ = app.update(Message::ContextMenu("a.md".into()));
    assert!(shows(&app, "Přidat záložku"));
}

#[test]
fn a_long_tab_name_is_shortened() {
    let long = "Hodně dlouhý název poznámky, který by zabral půlku lišty tabů";
    let file = format!("{long}.md");
    let (_dir, mut app) = open_vault_and_note(&[(file.as_str(), "x"), ("b.md", "B")], "b");
    let _ = app.update(Message::OpenNote(file.clone()));
    let shown = super::sidebar::ellipsize(long, app.ui_font.font, app.theme.font.size, 205.0);
    assert!(shown.ends_with('…'));
    assert!(shows(&app, &shown));
}

#[test]
fn deleting_to_the_vault_trash_can_be_undone() {
    let (dir, mut app) = open_vault_and_note(
        &[
            ("a.md", "A"),
            ("b.md", "B"),
            (".samar/config.toml", "[files]\ndelete-to = \"vault\"\n"),
        ],
        "b",
    );
    let _ = app.update(Message::ContextMenu("a.md".into()));
    click(&mut app, "Přesunout do koše (Delete)");
    assert!(!dir.path().join("a.md").exists());
    assert!(dir.path().join(".samar/trash/a.md").is_file());
    assert_eq!(app.message(), "Smazáno: a.md");
    click(&mut app, "Zpět");
    assert_eq!(fs::read_to_string(dir.path().join("a.md")).unwrap(), "A");
}

#[test]
fn deleting_goes_to_the_trash_by_default() {
    let (_dir, mut app) = open_vault_and_note(&[("a.md", "A"), ("b.md", "B")], "b");
    let _ = app.update(Message::ContextMenu("a.md".into()));
    assert!(shows(&app, "Přesunout do koše (Delete)"));
    // Koš systému test nepoužije; samotné smazání zkouší `new_note_rename_with_links_and_delete`.
    app.inform_trashed("a.md");
    assert_eq!(app.message(), "Smazáno: a.md");
    let undo = app.info.as_ref().and_then(|info| info.undo_trash.clone());
    assert_eq!(undo.as_deref(), Some("a.md"));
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

    // Navigace je vidět i se skrytým levým panelem.
    assert!(!app.side_panel_shown(super::Area::LeftPanel));
    assert!(shows(&app, "Soubory a odkazy"));

    // Klik na název modulu rozbalí jeho volby; přepínač volby (vpravo v jejím řádku) se zapíše
    // do konfigurace vaultu.
    let description = "Při dokončení úkolu doplnit ✅ s dnešním datem.";
    click(&mut app, "Úkoly a čas");
    assert!(!shows(&app, description));
    click(&mut app, "Úkoly");
    with_ui(&mut app, |ui| {
        let found = ui.find(text(description)).expect("popis volby v Nastavení");
        let bounds = found.visible_bounds().expect("viditelný popis");
        // Přepínač je u pravého okraje karty ve výšce názvu, který je nad popisem.
        ui.point_at(Point::new(controls_right() - 17.0, bounds.y - 11.0));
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
fn the_home_header_offers_a_new_note_and_search() {
    let dir = vault_dir(&[("a.md", "x")]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    // Hlavička plochy nahrazuje akce starého domovského tabu (UX-03): nová poznámka a hledání.
    click(&mut app, "Nová poznámka");
    assert!(app.prompt.is_some(), "Nová poznámka se ptá na název");
    let _ = app.update(Message::PromptCancel);
    // Pole „Hledat…“ v hlavičce otevře hledání v poznámkách (kliknutí na pole).
    with_ui(&mut app, |ui| {
        // Pole je vlevo od „Upravit plochu“ (široké 220 px).
        let edit = ui.find(text("Upravit plochu")).unwrap();
        let bounds = edit.visible_bounds().unwrap();
        ui.point_at(Point::new(bounds.x - 140.0, bounds.center_y()));
        let _ = ui.simulate(iced_test::simulator::click());
    });
    // Na počítači se hledání otevře v levém panelu (UX-21).
    assert!(app.side_search_open());
}

#[test]
fn ufo_illustrations_never_hide_content_in_a_small_window() {
    let names: Vec<String> = (0..30).map(|i| format!("p{i:02}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x")).collect();
    let dir = vault_dir(&files);
    let mut app = app();
    app.theme = samar_theme::Theme::preset("ufo").unwrap_or_default();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    // Velké i malé okno: obsah plochy a panelu je vidět, ilustrace se jen vynechají
    // (vejdou se jen do volného místa pod mřížkou).
    for size in [WINDOW, Size::new(720.0, 420.0)] {
        let mut ui = Simulator::with_size(Settings::default(), size, app.view());
        for label in ["Nová poznámka", "Denní poznámka", "Koš", "Nastavení", "p00"] {
            let target = ui
                .find(text(label))
                .unwrap_or_else(|error| panic!("{label:?} v okně {size:?} není: {error:?}"));
            assert!(target.visible_bounds().is_some(), "{label:?} v {size:?}");
        }
    }
}

/// Pravý okraj ovládacích prvků voleb v dialogu Nastavení uprostřed okna.
fn controls_right() -> f32 {
    let dialog = super::settings_view::dialog_size(WINDOW).expect("dialog");
    // Uvnitř rámečku dialogu (1 px).
    f32::midpoint(WINDOW.width, dialog.width) - 1.0 - super::settings_view::CONTROL_INSET
}

/// Klik na křížek v hlavičce Nastavení (první řádek, vpravo nahoře v dialogu).
fn click_close(app: &mut Samar) {
    let dialog = super::settings_view::dialog_size(WINDOW).expect("dialog");
    let right = f32::midpoint(WINDOW.width, dialog.width);
    let top = (WINDOW.height - dialog.height) / 2.0;
    with_ui(app, |ui| {
        ui.point_at(Point::new(right - 28.0 - 14.0, top + 18.0 + 20.0));
        let _ = ui.simulate(iced_test::simulator::click());
    });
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
    use super::settings::core_schema;
    let (_dir, mut app) = settings_in("general");
    // Všechny moduly zapnuté: každá volba jádra i modulu musí mít řádek ve svém oddílu.
    let ids: Vec<&'static str> = app.modules.manifests().map(|m| m.id).collect();
    for id in ids {
        let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
            id,
            enable: true,
        }));
    }
    // Bez voleb společného připojení k WebDAV, ty nahradila stránka Vaulty.
    let schema = app.shown_schema();
    assert!(schema.len() > core_schema().len());
    assert!(schema.len() > 60, "{}", schema.len());
    for setting in &schema {
        let section = setting.section;
        let page = app.page_of(section);
        assert!(
            page.is_some_and(|page| app.nav_order().contains(&page)),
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
        ("mezer vloží tab", "editor.indent", "editor"),
        ("editor.line-width", "editor.line-width", "editor"),
    ] {
        let _ = app.update(Message::Settings(SettingsMessage::Search(query.into())));
        assert!(shows(&app, "Hledání"), "{query}");
        let _ = app.update(Message::Settings(SettingsMessage::SearchSubmit));
        assert_eq!(window(&app), (section, Some(key)), "{query}");
    }
    // Modul najde hledání podle názvu; Enter otevře jeho skupinu a modul rozbalí.
    let _ = app.update(Message::Settings(SettingsMessage::Search(
        "synchronizace".into(),
    )));
    let _ = app.update(Message::Settings(SettingsMessage::SearchSubmit));
    assert_eq!(
        window(&app),
        (
            samar_core::ModuleGroup::Connections.id(),
            Some(super::modules::SYNC)
        )
    );
    // Volby připojení v kartě modulu nejsou, vede z ní odkaz na stránku Vaulty.
    assert!(!shows(&app, "Adresa WebDAV"));
    assert!(shows(
        &app,
        "Připojení se nastavuje pro každý vault zvlášť."
    ));
    click(&mut app, "Otevřít Vaulty");
    assert_eq!(window(&app).0, "vaults");
}

#[test]
fn reset_returns_a_changed_setting_to_its_default() {
    let (dir, mut app) = settings_in("editor");
    assert!(!shows(&app, "Vrátit výchozí"));
    let _ = app.update(Message::Settings(SettingsMessage::Step("editor.indent", 1)));
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(config.contains("indent = 1"), "{config}");
    assert!(shows(&app, "Nastaveno pro tento vault"));
    click(&mut app, "Vrátit výchozí");
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(!config.contains("indent"), "{config}");
    assert!(!shows(&app, "Vrátit výchozí"));
}

#[test]
fn a_module_group_switches_its_modules_and_counts_them() {
    let (_dir, mut app) = settings_in(super::modules::GRAPH);
    let group = samar_core::ModuleGroup::Documents;
    let total = app.modules.manifests().filter(|m| m.group == group).count();
    // Vše zapnuté: počet v navigaci není.
    assert!(!shows(&app, &format!("{total}/{total}")));
    let hint = "Zapni modul, aby se volby použily.";
    assert!(shows(&app, "Popisky uzlů") && !shows(&app, hint));
    let _ = app.update(Message::Settings(SettingsMessage::Module(
        super::modules::GRAPH,
        false,
    )));
    assert!(!app.module_on(super::modules::GRAPH));
    assert!(shows(&app, &format!("{}/{total}", total - 1)));
    // Vypnutý modul má kartu bez voleb.
    assert!(!shows(&app, "Popisky uzlů") && !shows(&app, hint));
    assert!(shows(&app, "Vypnuto – nezobrazuje se a neběží"));
    // Skok z hledání volbu ukáže i s vysvětlením.
    let _ = app.update(Message::Settings(SettingsMessage::Goto("graph.labels")));
    assert!(shows(&app, "Popisky uzlů") && shows(&app, hint));
}

#[test]
fn every_module_has_its_row_on_exactly_one_page() {
    let (_dir, mut app) = settings_in("general");
    let modules: Vec<_> = app.modules.manifests().map(|m| (m.name, m.group)).collect();
    for group in samar_core::ModuleGroup::ALL {
        let _ = app.update(Message::Settings(SettingsMessage::Section(group.id())));
        for (name, home) in &modules {
            // Některé názvy modulů mají i jiné prvky (plocha pod Nastavením), proto se hlídá
            // jen přítomnost na vlastní stránce.
            if *home == group {
                assert!(
                    shows(&app, name),
                    "{name} chybí na stránce {}",
                    group.name()
                );
            }
        }
    }
    // Zpětné apostrofy z popisů se nevypisují.
    let _ = app.update(Message::Settings(SettingsMessage::Section(
        samar_core::ModuleGroup::Blocks.id(),
    )));
    assert!(shows(
        &app,
        "Blok timeline vykreslí osu událostí (- [2004-02-04] Událost)."
    ));
}

#[test]
fn settings_are_closed_by_the_cross_and_not_by_a_click_beside_the_dialog() {
    let (_dir, mut app) = settings_in("general");
    let _ = app.update(Message::ToggleSidePanel(super::Area::LeftPanel));
    assert!(!app.side_panel_shown(super::Area::LeftPanel));
    // Klik do ztmavené aplikace nic neudělá ani s ní, ani s Nastavením.
    let tab = app
        .workspace
        .as_ref()
        .and_then(|ws| ws.tabs().active_path().map(str::to_owned));
    for at in [Point::new(5.0, 5.0), Point::new(40.0, 450.0)] {
        with_ui(&mut app, |ui| {
            ui.point_at(at);
            let _ = ui.simulate(iced_test::simulator::click());
        });
    }
    assert!(app.settings.is_some() && app.overlay.is_none());
    let after = app
        .workspace
        .as_ref()
        .and_then(|ws| ws.tabs().active_path());
    assert_eq!(after, tab.as_deref());
    assert!(!app.side_panel_shown(super::Area::LeftPanel));
    click_close(&mut app);
    assert!(app.settings.is_none());
    // Panel zůstal, jak byl.
    assert!(!app.side_panel_shown(super::Area::LeftPanel));
}

/// Stisk klávesy, jak ho pošle předplatné okna.
fn press(app: &mut Samar, key: iced::keyboard::Key, ctrl: bool, handled: bool) {
    let _ = app.update(Message::KeyPressed {
        key,
        modifiers: if ctrl {
            Modifiers::CTRL
        } else {
            Modifiers::empty()
        },
        handled,
    });
}

const ESCAPE: iced::keyboard::Key = iced::keyboard::Key::Named(Named::Escape);

fn comma() -> iced::keyboard::Key {
    iced::keyboard::Key::Character(",".into())
}

#[test]
fn ctrl_comma_opens_and_closes_settings_and_remembers_the_page() {
    let (dir, mut app) = settings_in("editor");
    press(&mut app, comma(), true, false);
    assert!(app.settings.is_none());
    press(&mut app, comma(), true, false);
    assert_eq!(app.settings.as_ref().map(|w| w.section), Some("editor"));
    // Textové pole vloží znak zkratky do hodnoty dřív, než dorazí zkratka: neuloží se.
    let draft =
        |value: &str| Message::Settings(SettingsMessage::Draft("index.exclude", value.to_owned()));
    let _ = app.update(draft("Archiv"));
    let _ = app.update(draft("Archiv,"));
    press(&mut app, comma(), true, true);
    assert!(app.settings.is_none());
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(config.contains("exclude = \"Archiv\""), "{config}");
}

#[test]
fn escape_closes_a_list_then_clears_the_search_then_closes_settings() {
    let (_dir, mut app) = settings_in("files");
    let _ = app.update(Message::Settings(SettingsMessage::Search("odkaz".into())));
    let _ = app.update(Message::Settings(SettingsMessage::Menu(true)));
    press(&mut app, ESCAPE, false, true);
    let window = app.settings.as_ref().expect("Nastavení");
    assert_eq!((window.search.as_str(), window.menu_epoch), ("odkaz", 1));
    // Esc zpracuje i pole hledání (pustí klávesnici), proto `handled`.
    press(&mut app, ESCAPE, false, true);
    let window = app.settings.as_ref().expect("Nastavení");
    assert_eq!((window.search.as_str(), window.section), ("", "files"));
    press(&mut app, ESCAPE, false, false);
    assert!(app.settings.is_none());
}

/// Fyzická klávesa pro test; stačí, že se různé klávesy liší.
fn physical(key: &iced::keyboard::Key) -> iced::keyboard::key::Physical {
    use iced::keyboard::Key;
    use iced::keyboard::key::{Code, NativeCode, Physical};
    match key {
        Key::Named(Named::Control) => Physical::Code(Code::ControlLeft),
        Key::Named(Named::Shift) => Physical::Code(Code::ShiftLeft),
        Key::Named(Named::Enter) => Physical::Code(Code::Enter),
        Key::Named(Named::Escape) => Physical::Code(Code::Escape),
        Key::Character(text) => {
            let code = text.chars().next().map_or(0, u32::from);
            Physical::Unidentified(NativeCode::Xkb(code))
        }
        _ => Physical::Unidentified(NativeCode::Unidentified),
    }
}

/// Okno, které si mezi překresleními pamatuje stav prvků (posun, otevřený seznam) jako skutečné.
struct Live {
    cache: Option<iced_test::runtime::user_interface::Cache>,
    renderer: iced::Renderer,
    size: Size,
}

impl Live {
    fn new() -> Self {
        Self::with_size(WINDOW)
    }

    fn with_size(size: Size) -> Self {
        use iced_test::core::renderer::Headless;
        let renderer =
            iced_test::futures::futures::executor::block_on(<iced::Renderer as Headless>::new(
                iced::Font::with_name("Fira Sans"),
                iced::Pixels(16.0),
                None,
            ))
            .expect("vykreslování bez okna");
        Self {
            cache: Some(iced_test::runtime::user_interface::Cache::default()),
            renderer,
            size,
        }
    }

    /// Klik na bod okna; vydané zprávy zpracuje aplikace a vrátí se.
    fn click(&mut self, app: &mut Samar, at: Point) -> Vec<Message> {
        let mut messages: Vec<Message> = Vec::new();
        let mut ui = iced_test::runtime::UserInterface::build(
            app.view(),
            self.size,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        // Ukazatel na místo nejdřív přijede: položku nabídky vybírá až najetí.
        let moved = iced::mouse::Event::CursorMoved { position: at };
        let events: Vec<iced::Event> = std::iter::once(iced::Event::Mouse(moved))
            .chain(iced_test::simulator::click())
            .collect();
        let _ = ui.update(
            &events,
            iced::mouse::Cursor::Available(at),
            &mut self.renderer,
            &mut iced_test::core::clipboard::Null,
            &mut messages,
        );
        self.cache = Some(ui.into_cache());
        for message in messages.clone() {
            let _ = app.update(message);
        }
        messages
    }

    /// Zpráva i s úlohami, které z ní vzejdou (operace nad prvky), jako v okně.
    fn send(&mut self, app: &mut Samar, message: Message) {
        use iced_test::futures::futures::{StreamExt, executor::block_on};
        use iced_test::runtime::{Action, task};
        let mut waiting = std::collections::VecDeque::from([message]);
        while let Some(message) = waiting.pop_front() {
            let Some(mut actions) = task::into_stream(app.update(message)) else {
                continue;
            };
            while let Some(action) = block_on(actions.next()) {
                match action {
                    Action::Output(message) => waiting.push_back(message),
                    Action::Widget(operation) => {
                        let mut ui = iced_test::runtime::UserInterface::build(
                            app.view(),
                            self.size,
                            self.cache.take().unwrap_or_default(),
                            &mut self.renderer,
                        );
                        let mut next = Some(operation);
                        while let Some(mut operation) = next.take() {
                            ui.operate(&self.renderer, operation.as_mut());
                            if let Outcome::Chain(chained) = operation.finish() {
                                next = Some(chained);
                            }
                        }
                        self.cache = Some(ui.into_cache());
                    }
                    _ => {}
                }
            }
        }
    }

    /// Ťuknutí na klávesu: stisk a uvolnění.
    fn key(&mut self, app: &mut Samar, key: iced::keyboard::Key, modifiers: Modifiers) {
        self.press(app, key.clone(), modifiers, false);
        self.release(app, key, modifiers);
    }

    /// Stisk klávesy, která zůstane dole; s `repeat` ho opakuje systém. Zprávy z prvků i z kořene
    /// okna zpracuje aplikace.
    fn press(
        &mut self,
        app: &mut Samar,
        key: iced::keyboard::Key,
        modifiers: Modifiers,
        repeat: bool,
    ) {
        let text = match &key {
            iced::keyboard::Key::Character(text) if !modifiers.command() => Some(text.clone()),
            iced::keyboard::Key::Named(Named::Enter) if repeat => Some("\r".into()),
            _ => None,
        };
        let event = iced::keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key: physical(&key),
            location: iced::keyboard::Location::Standard,
            modifiers,
            text,
            repeat,
        };
        self.keyboard(app, event);
    }

    fn release(&mut self, app: &mut Samar, key: iced::keyboard::Key, modifiers: Modifiers) {
        let event = iced::keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key: physical(&key),
            location: iced::keyboard::Location::Standard,
            modifiers,
        };
        self.keyboard(app, event);
    }

    /// Událost klávesnice stejnou cestou jako v okně.
    fn keyboard(&mut self, app: &mut Samar, event: iced::keyboard::Event) {
        let mut messages: Vec<Message> = Vec::new();
        let mut ui = iced_test::runtime::UserInterface::build(
            app.view(),
            self.size,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        let _ = ui.update(
            &[iced::Event::Keyboard(event)],
            iced::mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut iced_test::core::clipboard::Null,
            &mut messages,
        );
        self.cache = Some(ui.into_cache());
        for message in messages {
            self.send(app, message);
        }
    }

    fn named(&mut self, app: &mut Samar, key: Named) {
        self.key(app, iced::keyboard::Key::Named(key), Modifiers::empty());
    }

    /// Dojde Tabem na prvek `id`.
    fn tab_to(&mut self, app: &mut Samar, id: &iced::widget::Id) {
        for _ in 0..200 {
            self.named(app, Named::Tab);
            if focused(self, app) == [Some(id.clone())] {
                return;
            }
        }
        panic!("na {id:?} Tab nedojde");
    }

    /// Provede operaci nad prvky (posun) i s těmi, které na ni navazují.
    fn operate(&mut self, app: &Samar, operation: impl Operation<()> + 'static) {
        let mut ui = iced_test::runtime::UserInterface::build(
            app.view(),
            self.size,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        let mut next: Option<Box<dyn Operation<()>>> = Some(Box::new(operation));
        while let Some(mut operation) = next.take() {
            ui.operate(&self.renderer, operation.as_mut());
            if let Outcome::Chain(chained) = operation.finish() {
                next = Some(chained);
            }
        }
        self.cache = Some(ui.into_cache());
    }

    /// Vykreslené okno, čtyři bajty na bod.
    fn shot(&mut self, app: &Samar) -> Vec<u8> {
        use iced_test::core::renderer::Headless;
        let theme = app.theme();
        let mut ui = iced_test::runtime::UserInterface::build(
            app.view(),
            self.size,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        // Překryvná vrstva se rozloží při zpracování události překreslení.
        let redraw = iced::window::Event::RedrawRequested(Instant::now());
        let _ = ui.update(
            &[iced::Event::Window(redraw)],
            iced::mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut iced_test::core::clipboard::Null,
            &mut Vec::new(),
        );
        let style = iced::advanced::renderer::Style {
            text_color: iced::Color::WHITE,
        };
        let cursor = iced::mouse::Cursor::Unavailable;
        ui.draw(&mut self.renderer, &theme, &style, cursor);
        self.cache = Some(ui.into_cache());
        let size = Size::new(self.size.width as u32, self.size.height as u32);
        self.renderer.screenshot(size, 1.0, iced::Color::BLACK)
    }

    /// Dolní okraj nabídky (i se stínem) vykreslené pod výběrem `select`: kam až se pod ním okno liší od
    /// `closed` (snímek se zavřenou nabídkou). `None` = nabídka tam není.
    fn menu_bottom(&mut self, app: &Samar, select: iced::Rectangle, closed: &[u8]) -> Option<f32> {
        let open = self.shot(app);
        let width = self.size.width as usize;
        let columns = select.x as usize + 4..(select.x + select.width) as usize - 4;
        let rows = (select.y + select.height) as usize + 8..self.size.height as usize;
        rows.rev()
            .find(|y| {
                columns.clone().any(|x| {
                    let at = (y * width + x) * 4;
                    open[at..at + 4] != closed[at..at + 4]
                })
            })
            .map(|y| y as f32)
    }

    /// Poloha textu v okně po posunu; `None` = text není vidět.
    fn visible(&mut self, app: &Samar, label: &str) -> Option<iced::Rectangle> {
        use iced_test::selector::Selector;
        let mut ui = iced_test::runtime::UserInterface::build(
            app.view(),
            self.size,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        let mut find = text(label).find();
        ui.operate(
            &self.renderer,
            &mut iced::advanced::widget::operation::black_box(&mut find),
        );
        let found = match find.finish() {
            Outcome::Some(target) => target.and_then(|target| target.visible_bounds()),
            _ => None,
        };
        self.cache = Some(ui.into_cache());
        found
    }
}

#[test]
fn escape_really_closes_an_open_choice_list() {
    let (_dir, mut app) = settings_in("files");
    let mut live = Live::new();
    let label = live.visible(&app, "Nové poznámky").expect("volba");
    // Rozbalovací seznam je u pravého okraje karty.
    let at = Point::new(controls_right() - 12.0, label.y + 20.0);
    let menu = |messages: &[Message]| {
        messages.iter().find_map(|message| match message {
            Message::Settings(SettingsMessage::Menu(open)) => Some(*open),
            _ => None,
        })
    };
    assert_eq!(menu(&live.click(&mut app, at)), Some(true));
    press(&mut app, ESCAPE, false, false);
    assert!(app.settings.is_some(), "Esc zavírá nejdřív seznam");
    // Seznam je zavřený: další klik ho znovu otevře (otevřený by zavřel).
    assert_eq!(menu(&live.click(&mut app, at)), Some(true));
}

#[test]
fn a_new_page_starts_at_the_top_and_a_jump_scrolls_to_the_row() {
    use super::settings::{ScrollTarget, ScrollToFocus, settings_body_id};
    let (_dir, mut app) = settings_in("general");
    let scroll = |app: &Samar| app.settings.as_ref().and_then(|w| w.scroll);
    app.settings_message(SettingsMessage::Section("files"));
    assert_eq!(scroll(&app), Some(ScrollTarget::Top));

    // Skok na poslední volbu modulu ho rozbalí a řádek dostane do okna nahoru.
    let mut live = Live::new();
    let label = "Vlastnost s časem úpravy";
    app.settings_message(SettingsMessage::Goto("linter.modified-property"));
    assert_eq!(scroll(&app), Some(ScrollTarget::Jump));
    assert!(
        app.settings_memory
            .expanded
            .contains(super::modules::LINTER)
    );
    assert!(live.visible(&app, label).is_none());
    live.operate(&app, ScrollToFocus::new(ScrollTarget::Focus));
    let row = live.visible(&app, label).expect("řádek volby je vidět");
    assert!(row.y > 60.0 && row.y < WINDOW.height, "{row:?}");

    // Posun by na další stránce zůstal; `Top` ho vynuluje.
    let first = "Úkoly a čas";
    app.settings_message(SettingsMessage::Section(super::modules::TASKS));
    app.settings_message(SettingsMessage::Section(first_group()));
    assert_eq!(scroll(&app), Some(ScrollTarget::Top));
    live.operate(
        &app,
        iced::advanced::widget::operation::scrollable::scroll_to(
            settings_body_id(),
            iced::advanced::widget::operation::scrollable::AbsoluteOffset {
                x: Some(0.0),
                y: Some(0.0),
            },
        ),
    );
    assert!(live.visible(&app, first).is_some());
    assert!(live.visible(&app, "Datum dokončení").is_some());
}

fn first_group() -> &'static str {
    samar_core::ModuleGroup::Tasks.id()
}

#[test]
fn an_unfinished_value_is_saved_on_leaving_and_an_invalid_one_stops_it() {
    let (dir, mut app) = settings_in("files");
    let config = || fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap_or_default();
    let send = |app: &mut Samar, message| {
        let _ = app.update(Message::Settings(message));
    };
    let draft = |key, value: &str| SettingsMessage::Draft(key, value.to_owned());
    // Změna stránky.
    send(&mut app, draft("attachments.folder", "Obrázky"));
    assert!(!config().contains("Obrázky"));
    send(&mut app, SettingsMessage::Section("editor"));
    assert!(config().contains("folder = \"Obrázky\""), "{}", config());
    // Přechod do jiného pole.
    send(&mut app, draft("editor.indent", "4"));
    send(&mut app, draft("editor.line-width", "7"));
    assert!(config().contains("indent = 4"), "{}", config());
    assert!(!config().contains("line-width"), "{}", config());
    // Ztráta klávesnice po kliku jinam.
    send(&mut app, draft("editor.line-width", "700"));
    send(&mut app, SettingsMessage::Blur("editor.line-width"));
    assert!(config().contains("line-width = 700"), "{}", config());
    // Neplatná hodnota: Nastavení zůstane otevřené a ukáže ji i s chybou.
    send(&mut app, draft("editor.indent", "nula"));
    send(&mut app, SettingsMessage::Search("tema".into()));
    send(&mut app, SettingsMessage::Close);
    let window = app.settings.as_ref().expect("zavření se zastavilo");
    assert_eq!(
        (window.section, window.focus),
        ("editor", Some("editor.indent"))
    );
    assert!(shows(&app, "Odsazení musí být číslo od 0 do 8."));
    send(&mut app, SettingsMessage::Section("files"));
    assert_eq!(app.settings.as_ref().map(|w| w.section), Some("editor"));
    // Zahození změny odchod uvolní a uložená hodnota zůstane.
    click(&mut app, "Zahodit změnu");
    send(&mut app, draft("editor.line-width", "800"));
    send(&mut app, SettingsMessage::Close);
    assert!(app.settings.is_none());
    assert!(config().contains("indent = 4") && config().contains("line-width = 800"));
}

#[test]
fn an_enter_in_an_untouched_field_keeps_its_value() {
    let (dir, mut app) = settings_in("files");
    let send = |app: &mut Samar, message| {
        let _ = app.update(Message::Settings(message));
    };
    send(
        &mut app,
        SettingsMessage::Draft("attachments.folder", "Obrázky".into()),
    );
    send(&mut app, SettingsMessage::Commit("attachments.folder"));
    send(&mut app, SettingsMessage::Commit("attachments.folder"));
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(config.contains("Obrázky"), "{config}");
}

#[test]
fn a_narrow_window_goes_back_step_by_step() {
    let (_dir, mut app) = settings_in("editor");
    let size = Size::new(400.0, 800.0);
    let _ = app.update(Message::WindowSized(size));
    let sees = |app: &Samar, label: &str| {
        let mut ui = Simulator::with_size(Settings::default(), size, app.view());
        ui.find(text(label)).is_ok()
    };
    assert!(sees(&app, "‹ Oddíly") && !sees(&app, "APLIKACE"));
    press(&mut app, ESCAPE, false, false);
    assert!(sees(&app, "APLIKACE") && !sees(&app, "‹ Oddíly"));
    press(&mut app, ESCAPE, false, false);
    assert!(app.settings.is_none());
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
        for label in ["Vzhled", "Velikost písma", "Barevné tagy", "Motiv"] {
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

// Plocha Domů (ADR 0058, #297).

use samar_core::dashboard::{self, Rect, WidgetKind};

use super::home::{Corner, Grab, HomeMessage};

/// Otevře vault s poznámkami; plocha Domů se ukáže sama.
fn home_in(files: &[(&str, &str)]) -> (tempfile::TempDir, Samar) {
    let dir = vault_dir(files);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    (dir, app)
}

fn home(app: &mut Samar, message: HomeMessage) {
    let _ = app.update(Message::Home(message));
}

fn kinds(app: &Samar) -> Vec<String> {
    app.home
        .dashboard
        .widgets
        .iter()
        .map(|w| w.kind.clone())
        .collect()
}

fn home_file(dir: &tempfile::TempDir) -> std::path::PathBuf {
    dir.path()
        .join(".samar")
        .join("dashboards")
        .join("home.toml")
}

fn open_note_path(app: &Samar) -> Option<String> {
    app.workspace
        .as_ref()
        .and_then(|w| w.note())
        .map(|n| n.relative().to_owned())
}

#[test]
fn opening_a_vault_shows_the_default_home_without_writing_a_file() {
    let (dir, app) = home_in(&[("a.md", "A")]);
    assert!(app.home_visible());
    for label in [
        "Upravit plochu",
        "Nová poznámka",
        "Denní poznámka",
        "Úkoly dnes",
        "Nedávné poznámky",
        "Rychlý zápis",
        "Založit a psát",
    ] {
        assert!(shows(&app, label), "{label}");
    }
    assert_eq!(app.home.dashboard, dashboard::default_home());
    assert!(!home_file(&dir).exists(), "soubor vzniká až při úpravě");
}

#[test]
fn edit_mode_adds_removes_and_restores_widgets_and_saves_the_file() {
    let (dir, mut app) = home_in(&[("a.md", "A")]);
    click(&mut app, "Upravit plochu");
    assert!(app.home.editing);
    for label in [
        "Hotovo",
        "Vrátit výchozí",
        "Přidat widget",
        "Z MODULŮ",
        "VLASTNÍ OBSAH",
    ] {
        assert!(shows(&app, label), "{label}");
    }
    // Přidání kliknutím na položku nabídky.
    click(&mut app, "Hledání");
    assert!(kinds(&app).contains(&"search".to_owned()));
    let saved = fs::read_to_string(home_file(&dir)).unwrap();
    assert!(saved.contains("kind = \"search\""), "{saved}");
    // Odebrání.
    let before = app.home.dashboard.widgets.len();
    home(&mut app, HomeMessage::Remove(0));
    assert_eq!(app.home.dashboard.widgets.len(), before - 1);
    assert!(!kinds(&app).contains(&"daily-note".to_owned()));
    // Vrátit výchozí.
    click(&mut app, "Vrátit výchozí");
    assert_eq!(app.home.dashboard, dashboard::default_home());
    let (read, _) = dashboard::read(&home_file(&dir));
    assert_eq!(read, dashboard::default_home());
    click(&mut app, "Hotovo");
    assert!(!app.home.editing);
}

/// Hlavička dlaždice Úkoly dnes: popisek velikosti „4 × 4“ (název může být v úzké dlaždici
/// zkrácený s výpustkou).
fn tasks_title() -> impl FnMut(Candidate<'_>) -> Option<Target> + Send {
    |candidate| match candidate {
        Candidate::Text {
            content: "4\u{a0}×\u{a0}4",
            ..
        } => Some(Target::from(candidate)),
        _ => None,
    }
}

#[test]
fn dragging_the_header_moves_a_widget_and_others_make_room() {
    let (dir, mut app) = home_in(&[("a.md", "A")]);
    home(&mut app, HomeMessage::Edit(true));
    // Stisk na hlavičce Úkolů a tažení doleva: widget se posune o sloupce vlevo.
    with_ui(&mut app, |ui| {
        let target = ui.find(tasks_title()).unwrap();
        let at = target.visible_bounds().unwrap().center();
        ui.point_at(at);
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: at,
        })]);
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))]);
    });
    assert!(app.home.drag.is_some(), "stisk na hlavičce začne tažení");
    with_ui(&mut app, |ui| {
        let target = ui.find(tasks_title()).unwrap();
        let from = target.visible_bounds().unwrap().center();
        let to = Point::new((from.x - 500.0).max(320.0), from.y);
        ui.point_at(to);
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: to,
        })]);
    });
    let _ = app.update(Message::PointerReleased);
    assert!(app.home.drag.is_none());
    let tasks = app.home.dashboard.widgets[1].rect;
    assert_eq!(
        app.home.dashboard.widgets[1].known(),
        Some(WidgetKind::Tasks)
    );
    assert!(tasks.x < 8, "{tasks:?}");
    assert_eq!(tasks.y, 0);
    // Denní poznámka se odsunula, nic se nepřekrývá.
    let daily = app.home.dashboard.widgets[0].rect;
    assert!(!daily.overlaps(&tasks));
    assert!(home_file(&dir).exists());
}

#[test]
fn dragging_a_corner_resizes_and_labels_the_size() {
    let (_dir, mut app) = home_in(&[("a.md", "A")]);
    home(&mut app, HomeMessage::Edit(true));
    let cell = (100.0, 92.0);
    home(
        &mut app,
        HomeMessage::Pointer {
            at: Point::new(500.0, 300.0),
            cell,
        },
    );
    home(
        &mut app,
        HomeMessage::Grab(1, Grab::Resize(Corner::BottomRight)),
    );
    home(
        &mut app,
        HomeMessage::Pointer {
            at: Point::new(500.0, 300.0 + 2.0 * 92.0),
            cell,
        },
    );
    // Během tažení náhled s popiskem rozměru.
    assert!(shows(&app, "4 sloupce × 6 řádků"));
    let _ = app.update(Message::PointerReleased);
    assert_eq!(app.home.dashboard.widgets[1].rect, Rect::new(8, 0, 4, 6));
}

#[test]
fn a_narrow_window_stacks_the_widgets_in_one_column() {
    let (_dir, app) = home_in(&[("a.md", "A")]);
    for width in [900.0, 700.0] {
        let size = Size::new(width, 900.0);
        let mut ui = Simulator::with_size(Settings::default(), size, app.view());
        let mut tops = Vec::new();
        for label in ["Denní poznámka", "Úkoly dnes"] {
            let target = ui
                .find(text(label))
                .unwrap_or_else(|error| panic!("{label:?} v okně {width}: {error:?}"));
            let bounds = target.bounds();
            assert!(
                bounds.x >= 0.0 && bounds.x + bounds.width <= width,
                "{label:?} v okně {width}: {bounds:?}"
            );
            tops.push(bounds.y);
        }
        // Úkoly jsou pod denní poznámkou (jeden sloupec), ne vedle ní.
        assert!(tops[1] > tops[0] + 100.0, "okno {width}: {tops:?}");
    }
}

#[test]
fn a_broken_home_file_shows_the_default_and_is_kept_aside_on_edit() {
    let (dir, mut app) = home_in(&[
        ("a.md", "A"),
        (".samar/dashboards/home.toml", "[[widget]\nrozbité"),
    ]);
    assert_eq!(app.home.dashboard, dashboard::default_home());
    assert!(
        app.notice
            .as_deref()
            .is_some_and(|n| n.contains("poškozený")),
        "{:?}",
        app.notice
    );
    assert_eq!(
        fs::read_to_string(home_file(&dir)).unwrap(),
        "[[widget]\nrozbité",
        "nic se tiše nepřepsalo"
    );
    home(&mut app, HomeMessage::Edit(true));
    home(&mut app, HomeMessage::Add(WidgetKind::Search));
    let backup = dir.path().join(".samar/dashboards/home.toml.poskozeny");
    assert_eq!(fs::read_to_string(backup).unwrap(), "[[widget]\nrozbité");
    assert!(dashboard::parse(&fs::read_to_string(home_file(&dir)).unwrap()).is_ok());
}

#[test]
fn the_block_widget_shows_the_result_of_a_script_block_not_its_source() {
    let (_dir, mut app) = home_in(&[
        ("a.md", "A"),
        (
            "Skripty.md",
            "# Skripty\n\n```samar-js\nui.text(\"Výsledek skriptu\")\n```\n",
        ),
    ]);
    home(&mut app, HomeMessage::Edit(true));
    home(&mut app, HomeMessage::Add(WidgetKind::Block));
    let index = app.home.dashboard.widgets.len() - 1;
    home(
        &mut app,
        HomeMessage::SetOption(index, "note", "Skripty".into()),
    );
    home(&mut app, HomeMessage::Edit(false));
    let view = app
        .home
        .block_views
        .get(&("Skripty.md".to_owned(), 1))
        .expect("blok se kreslí editorem");
    let results = view.scripts();
    assert_eq!(results.len(), 1, "{results:?}");
    let output = results.values().next().unwrap();
    assert!(output.error.is_none(), "{output:?}");
    assert!(
        format!("{:?}", output.nodes).contains("Výsledek skriptu"),
        "{output:?}"
    );
}

#[test]
fn the_chosen_startup_note_is_typed_next_to_the_choice() {
    let (dir, mut app) = home_in(&[("a.md", "A"), ("Plán.md", "# Plán")]);
    home(&mut app, HomeMessage::Edit(true));
    assert!(!shows(
        &app,
        "Napište poznámku; bez ní se otevře plocha Domů."
    ));
    home(&mut app, HomeMessage::Startup("note"));
    assert!(shows(
        &app,
        "Napište poznámku; bez ní se otevře plocha Domů."
    ));
    home(&mut app, HomeMessage::Homepage("Plá".into()));
    assert!(shows(&app, "Taková poznámka není; otevře se plocha Domů."));
    home(&mut app, HomeMessage::Homepage("Plán".into()));
    assert!(shows(&app, "Tahle poznámka se otevře při spuštění."));
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(
        config.contains("startup = \"note\"") && config.contains("homepage = \"Plán\""),
        "{config}"
    );
}

#[test]
fn unknown_widgets_stay_in_the_file() {
    let file = "name = \"Domů\"\n[[widget]]\nkind = \"pocasi\"\nx = 0\ny = 0\nw = 4\nh = 2\n\
                [widget.options]\nmesto = \"Brno\"\n";
    let (dir, mut app) = home_in(&[("a.md", "A"), (".samar/dashboards/home.toml", file)]);
    assert!(shows(&app, "Neznámý widget „pocasi“"));
    home(&mut app, HomeMessage::Edit(true));
    home(&mut app, HomeMessage::Add(WidgetKind::Recent));
    let saved = fs::read_to_string(home_file(&dir)).unwrap();
    assert!(saved.contains("kind = \"pocasi\"") && saved.contains("mesto = \"Brno\""));
}

#[test]
fn a_switched_off_module_offers_to_switch_it_on_instead_of_adding() {
    let (_dir, mut app) = home_in(&[("a.md", "A")]);
    let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
        id: super::modules::GRAPH,
        enable: false,
    }));
    home(&mut app, HomeMessage::Edit(true));
    assert!(shows(&app, "Zapnout modul"));
    let before = app.home.dashboard.widgets.len();
    home(&mut app, HomeMessage::Add(WidgetKind::Graph));
    assert_eq!(app.home.dashboard.widgets.len(), before);
    click(&mut app, "Graf");
    assert!(app.module_on(super::modules::GRAPH));
    // Widget vypnutého modulu na ploše nabídne zapnutí místo obsahu.
    let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
        id: super::modules::CALENDAR,
        enable: false,
    }));
    home(&mut app, HomeMessage::Edit(false));
    assert!(!app.module_on(super::modules::CALENDAR));
    assert!(shows(&app, "Modul Kalendář je vypnutý."));
}

#[test]
fn the_quick_note_appends_to_todays_daily_note() {
    let (dir, mut app) = home_in(&[("a.md", "A")]);
    let index = app
        .home
        .dashboard
        .widgets
        .iter()
        .position(|w| w.known() == Some(WidgetKind::QuickNote))
        .unwrap();
    for c in "Myšlenka".chars() {
        home(
            &mut app,
            HomeMessage::QuickEdit(
                index,
                iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(c)),
            ),
        );
    }
    // Tlačítko je na dlaždici (dole na ploše, v okně testu případně pod okrajem).
    assert!(shows(&app, "Uložit"));
    home(&mut app, HomeMessage::QuickSave(index));
    let path = app.today_note_path().unwrap();
    let written = fs::read_to_string(dir.path().join(&path)).unwrap();
    assert_eq!(written, "Myšlenka\n");
    assert!(
        app.home
            .quick
            .get(&index)
            .is_some_and(|c| c.text().trim().is_empty())
    );
}

#[test]
fn the_startup_option_opens_home_daily_or_a_chosen_note() {
    // Bez volby a bez homepage: plocha Domů.
    let (_dir, app) = home_in(&[("a.md", "A")]);
    assert!(app.home_visible());
    // Starší vault s homepage: vybraná poznámka (zpětná kompatibilita).
    let (_dir, app) = home_in(&[("a.md", "A"), (".samar/config.toml", "homepage = \"a\"\n")]);
    assert_eq!(open_note_path(&app), Some("a.md".to_owned()));
    // Denní poznámka.
    let (dir, app) = home_in(&[
        ("a.md", "A"),
        (".samar/config.toml", "startup = \"daily\"\n"),
    ]);
    let path = app.today_note_path().unwrap();
    assert_eq!(open_note_path(&app), Some(path.clone()));
    assert!(dir.path().join(path).exists());
    // Volba z nabídky „Přidat widget“ se zapíše do config.toml vaultu.
    let (dir, mut app) = home_in(&[("a.md", "A")]);
    home(&mut app, HomeMessage::Startup("last"));
    let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
    assert!(config.contains("startup = \"last\""), "{config}");
}

/// Ikony ovládacích prvků (`icons::glyph`) v okně velikosti `size` vlevo od `right` a nad
/// `bottom`: celé a viditelné meze každé z nich.
fn icons_in(
    app: &Samar,
    size: Size,
    right: f32,
    bottom: f32,
) -> Vec<(iced::Rectangle, Option<iced::Rectangle>)> {
    use std::sync::{Arc, Mutex, PoisonError};
    let found = Arc::new(Mutex::new(Vec::new()));
    let icon = iced::widget::Id::new(crate::icons::ICON_ID);
    {
        let found = Arc::clone(&found);
        let mut ui = Simulator::with_size(Settings::default(), size, app.view());
        let _ = ui.find(move |candidate: Candidate<'_>| -> Option<Target> {
            if let Candidate::Container {
                id: Some(id),
                bounds,
                visible_bounds,
            } = candidate
                && *id == icon
                && bounds.x < right
                && bounds.y < bottom
            {
                found
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((bounds, visible_bounds));
            }
            None
        });
    }
    found.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[test]
fn the_section_icons_wrap_instead_of_being_cut_off_in_a_narrow_panel() {
    let dir = vault_dir(&[("a.md", "x")]);
    let mut app = app();
    // UFO (vesmírné ikony) a všechny moduly zapnuté: nejvíc ikon v řadě.
    app.theme = samar_theme::Theme::preset("ufo").unwrap_or_default();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let ids: Vec<&'static str> = app.modules.manifests().map(|m| m.id).collect();
    for id in ids {
        let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
            id,
            enable: true,
        }));
    }
    let vault = app
        .workspace
        .as_ref()
        .map(|w| w.vault().name().to_owned())
        .unwrap();
    // Skrytí panelu a šest sekcí (Domů, Hledat, Úkoly, Kalendář, Graf, Moduly).
    const CELLS: usize = 7;
    let iced::widget::pane_grid::Node::Split { id: split, .. } = app.panes.layout().clone() else {
        panic!("levý panel není oddělený");
    };
    for ratio in [0.25, 0.15, 0.1, 0.0] {
        let _ = app.update(Message::Resized(iced::widget::pane_grid::ResizeEvent {
            split,
            ratio,
        }));
        // Šířka levého panelu (nejmenší je 120 px, `MIN_PANEL_WIDTH`).
        let panel = (WINDOW.width * ratio).max(120.0);
        // Řada ikon sekcí je nad hlavičkou vaultu (ta má vlastní dvě ikony). V úzkém panelu
        // je název vaultu zkrácený na „začátek…“.
        let header = {
            let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
            ui.find(|candidate: Candidate<'_>| match candidate {
                Candidate::Text { content, .. }
                    if content == vault
                        || content
                            .strip_suffix('…')
                            .is_some_and(|start| vault.starts_with(start)) =>
                {
                    Some(Target::from(candidate))
                }
                _ => None,
            })
            .unwrap()
            .bounds()
            .y
        };
        let row = icons_in(&app, WINDOW, panel, header);
        assert_eq!(row.len(), CELLS, "poměr {ratio}: {row:?}");
        for (bounds, visible) in &row {
            assert_eq!(
                *visible,
                Some(*bounds),
                "poměr {ratio}: ikona {bounds:?} je oříznutá (panel {panel} px)"
            );
            assert!(
                bounds.x + bounds.width <= panel,
                "poměr {ratio}: ikona {bounds:?} přesahuje panel {panel} px"
            );
        }
        let mut lines: Vec<i32> = row.iter().map(|(b, _)| b.y.round() as i32).collect();
        lines.sort_unstable();
        lines.dedup();
        if ratio >= 0.25 {
            assert_eq!(lines.len(), 1, "široký panel má ikony v jednom řádku");
        } else {
            assert!(lines.len() > 1, "poměr {ratio}: úzký panel ikony zalomí");
        }
    }
}

/// Stránka Vaulty v izolovaném prostředí: otevřený vault `otevreny` a známý `druhy`.
#[cfg(unix)]
struct Vaults {
    dir: tempfile::TempDir,
    app: Samar,
    _tool: std::sync::MutexGuard<'static, ()>,
}

#[cfg(unix)]
impl Vaults {
    fn new(config: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let _tool = crate::secrets::tests::fake_tool(dir.path());
        fs::create_dir_all(dir.path().join("config")).unwrap();
        fs::write(dir.path().join("config/config.toml"), config).unwrap();
        let mut app = app();
        app.global_config = Some(dir.path().join("config/config.toml"));
        app.recent_path = Some(dir.path().join("recent-vaults.toml"));
        for name in ["druhy", "otevreny"] {
            fs::create_dir_all(dir.path().join(name)).unwrap();
            fs::write(dir.path().join(name).join("a.md"), "A").unwrap();
            let _ = app.update(Message::OpenVault(dir.path().join(name)));
        }
        let _ = app.update(Message::OpenSettings);
        let _ = app.update(Message::Settings(SettingsMessage::Section("vaults")));
        Self { dir, app, _tool }
    }

    /// Skutečná cesta vaultu, jak ji drží seznam.
    fn vault(&self, name: &str) -> std::path::PathBuf {
        fs::canonicalize(self.dir.path()).unwrap().join(name)
    }

    fn send(&mut self, message: super::vaults::VaultsMessage) {
        let _ = self
            .app
            .update(Message::Settings(SettingsMessage::Vaults(message)));
    }

    fn fill(&mut self, url: &str, password: &str) {
        use super::vaults::{FormEdit, Hidden, VaultsMessage};
        for edit in [
            FormEdit::Url(url.into()),
            FormEdit::User("user".into()),
            FormEdit::Password(Hidden(password.into())),
        ] {
            self.send(VaultsMessage::Edit(edit));
        }
    }

    /// Uloží formulář a dočká se klíčenky.
    fn save(&mut self) {
        self.send(super::vaults::VaultsMessage::Save);
        self.settle();
    }

    /// Dočká se klíčenky.
    fn settle(&mut self) {
        super::keyring::tests::settle(&mut self.app);
    }

    /// Klíčenka přestane odpovídat (čeká na odemčení), nebo začne.
    fn hold(&self, on: bool) {
        let file = self.dir.path().join("hold");
        if on {
            fs::write(file, "").unwrap();
        } else {
            fs::remove_file(file).unwrap();
        }
    }

    /// Klíčenka odmítne uložit klíče, které obsahují `key`.
    fn refuse(&self, key: &str) {
        fs::write(self.dir.path().join("fail"), key).unwrap();
    }

    fn setting(&mut self, message: SettingsMessage) {
        let _ = self.app.update(Message::Settings(message));
    }

    /// Klik na křížek hlavního okna.
    fn close(&mut self) {
        let _ = self.app.update(Message::CloseRequested);
    }

    fn exiting(&self) -> bool {
        self.app.keyring.exiting
    }

    fn root(&self) -> std::path::PathBuf {
        let workspace = self.app.workspace.as_ref().unwrap();
        workspace.vault().root().to_owned()
    }

    /// Připojí otevřený vault a dočká se klíčenky.
    fn connect(&mut self) {
        let vault = self.vault("otevreny");
        self.send(super::vaults::VaultsMessage::Connect(vault));
        self.fill(DAV, "tajne-heslo");
        self.save();
    }

    fn form_open(&self) -> bool {
        let window = self.app.settings.as_ref();
        window.is_some_and(|window| window.vaults.form.is_some())
    }

    fn connections(&self) -> String {
        fs::read_to_string(self.dir.path().join("config/sync.toml")).unwrap_or_default()
    }
}

#[cfg(unix)]
const DAV: &str = "https://dav.example.com/poznamky";

/// Plán první synchronizace se po uložení počítá jen pro otevřený vault; připojení jiného
/// vaultu nic nespouští.
#[cfg(unix)]
#[test]
fn saving_a_connection_of_another_vault_starts_no_plan() {
    let mut page = Vaults::new("");
    page.app.sync.quiet_save = false;
    let other = page.vault("druhy");
    page.send(super::vaults::VaultsMessage::Connect(other));
    page.fill(DAV, "tajne-heslo");
    page.save();
    assert!(!page.app.sync_running());
    assert!(shows(&page.app, "Uloženo, zatím neověřeno."));
}

#[cfg(unix)]
#[test]
fn the_vaults_page_lists_known_vaults_and_has_no_scope_menu() {
    let mut page = Vaults::new("");
    let sections: Vec<&str> = page.app.nav_order();
    let files = sections.iter().position(|id| *id == "files").unwrap();
    assert_eq!(sections[files + 1], "vaults");
    for label in [
        "Vaulty",
        "otevreny",
        "druhy",
        "otevřený",
        "Nepřipojeno",
        "Otevřít",
        "Otevřít jinou složku…",
    ] {
        assert!(shows(&page.app, label), "{label}");
    }
    assert!(!shows(&page.app, "Platí pro") && !shows(&page.app, "jen všechny vaulty"));
    // Nastavení jiného vaultu: „Platí pro“ se přepne a ukáže se Obecné.
    let other = page.vault("druhy");
    page.send(super::vaults::VaultsMessage::Show(other.clone(), "general"));
    let window = page.app.settings.as_ref().unwrap();
    assert_eq!(window.section, "general");
    assert_eq!(window.scope, super::settings::Scope::Other(other));
    // Složka, která zmizela, v seznamu zůstane s poznámkou a otevřít nejde.
    fs::remove_dir_all(page.vault("druhy")).unwrap();
    let _ = page
        .app
        .update(Message::Settings(SettingsMessage::Section("vaults")));
    assert!(shows(&page.app, "složka nenalezena") && !shows(&page.app, "Otevřít"));
}

#[cfg(unix)]
#[test]
fn a_vault_is_opened_from_the_vaults_page() {
    let mut page = Vaults::new("");
    click(&mut page.app, "Otevřít");
    let root = |page: &Vaults| {
        let workspace = page.app.workspace.as_ref().unwrap();
        workspace.vault().root().to_owned()
    };
    assert_eq!(root(&page), page.vault("druhy"));
    assert!(shows(&page.app, "Otevřít"), "nabízí se zase ten první");
    // Vault, který mezitím zmizel: stránka to řekne.
    fs::remove_dir_all(page.vault("otevreny")).unwrap();
    click(&mut page.app, "Otevřít");
    assert_eq!(root(&page), page.vault("druhy"));
    let notice = page.app.notice.clone().unwrap();
    assert!(shows(&page.app, &notice), "{notice}");
    assert!(!shows(&page.app, "otevreny"));
}

#[cfg(unix)]
#[test]
fn a_vault_is_removed_from_the_list_after_a_confirmation() {
    let mut page = Vaults::new("");
    let other = page.vault("druhy");
    // Okno zrovna ukazuje nastavení odebíraného vaultu.
    let scope = super::settings::Scope::Other(other.clone());
    let _ = page
        .app
        .update(Message::Settings(SettingsMessage::Scope(scope)));
    click(&mut page.app, "Odebrat ze seznamu");
    assert!(shows(&page.app, "Odebrat vault „druhy“ ze seznamu?"));
    let _ = page.app.update(Message::PromptCancel);
    assert_eq!(page.app.recent.paths().len(), 2);
    click(&mut page.app, "Odebrat ze seznamu");
    click(&mut page.app, "Odebrat (Enter)");
    assert_eq!(page.app.recent.paths(), [page.vault("otevreny")]);
    assert!(other.join("a.md").exists(), "soubory zůstanou");
    assert!(!shows(&page.app, "druhy") && !shows(&page.app, "Odebrat ze seznamu"));
    let window = page.app.settings.as_ref().unwrap();
    assert_eq!(window.scope, super::settings::Scope::Vault);
    assert_eq!(window.scopes.len(), 2);
}

#[cfg(unix)]
#[test]
fn a_vault_is_connected_edited_and_disconnected_in_its_card() {
    use super::vaults::{FormEdit, VaultsMessage};
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    click(&mut page.app, "Připojit WebDAV…");
    assert!(shows(&page.app, "Adresa WebDAV") && !shows(&page.app, "Heslo k šifrování"));
    page.fill(DAV, "tajne-heslo");
    let window = format!("{:?}", page.app.settings);
    assert!(!window.contains("tajne-heslo"), "heslo se nevypisuje");
    page.send(VaultsMessage::Edit(FormEdit::Encrypt(true)));
    assert!(shows(&page.app, "Heslo k šifrování"));
    page.send(VaultsMessage::Edit(FormEdit::Encrypt(false)));
    page.send(VaultsMessage::Edit(FormEdit::IntervalStep(10)));
    page.send(VaultsMessage::Save);
    // Klíčenka se ptá na pozadí, formulář zatím čeká.
    assert!(shows(&page.app, "Čekám na klíčenku…"));
    page.send(VaultsMessage::Edit(FormEdit::Url(
        "https://jiny.example.com".into(),
    )));
    page.send(VaultsMessage::Cancel);
    page.settle();
    // Jedna zpráva o výsledku, ne potvrzení a vedle něj „neověřeno“.
    assert!(shows(&page.app, "Uloženo, zatím neověřeno."));
    assert!(
        !shows(&page.app, "Připojení uloženo.") && !shows(&page.app, "Uloženo, zatím neověřeno")
    );
    // Jak se synchronizuje, říká karta jako u kalendáře.
    assert!(shows(
        &page.app,
        "Automaticky začne až po první synchronizaci."
    ));
    let status = format!("WebDAV: {DAV} · uživatel user");
    assert!(shows(&page.app, &status) && !shows(&page.app, "Adresa WebDAV"));
    let written = page.connections();
    assert!(written.contains("interval = 10"), "{written}");
    assert!(!written.contains("heslo"), "{written}");

    // Úprava bez zadání hesla nechá uložené.
    click(&mut page.app, "Upravit připojení");
    page.send(VaultsMessage::Edit(FormEdit::Interval("30".into())));
    page.save();
    assert!(page.connections().contains("interval = 30"));
    let key = crate::secrets::vault_key("sync.password", &vault);
    let saved = crate::secrets::lookup(&key).unwrap();
    assert_eq!(saved.as_deref(), Some("tajne-heslo"));

    click(&mut page.app, "Odpojit");
    assert!(shows(&page.app, "Odpojit vault „otevreny“ od WebDAV?"));
    confirm_disconnect(&mut page);
    page.settle();
    assert!(!shows(&page.app, &status) && shows(&page.app, "Připojit WebDAV…"));
    assert_eq!(crate::secrets::lookup(&key), Ok(None));
    assert!(vault.join("a.md").exists());
}

#[cfg(unix)]
#[test]
fn a_slow_keyring_never_blocks_the_vaults_page() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    page.connect();
    assert!(shows(&page.app, "Heslo: uložené v klíčence"));
    // Kdyby se na klíčenku čekalo v hlavním vlákně, test by tu zůstal stát.
    page.hold(true);
    page.app.close_settings();
    let _ = page.app.update(Message::OpenSettings);
    page.setting(SettingsMessage::Section("vaults"));
    assert!(shows(&page.app, "Heslo: Zjišťuji…"));
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault.clone()));
    // Karta i formulář: heslo a heslo k šifrování.
    let placeholders = |page: &mut Vaults| -> Vec<&str> {
        let window = page.app.settings.as_mut().unwrap();
        window.vaults.secrets().map(|s| s.placeholder()).collect()
    };
    assert_eq!(placeholders(&mut page), ["zjišťuji, jestli je uložené…"; 4]);
    page.hold(false);
    page.settle();
    let saved = "uložené, ponech prázdné";
    assert_eq!(placeholders(&mut page), [saved, "", saved, ""]);
    page.send(VaultsMessage::Cancel);
    assert!(shows(&page.app, "Heslo: uložené v klíčence"));

    page.hold(true);
    click(&mut page.app, "Odpojit");
    confirm_disconnect(&mut page);
    assert!(shows(&page.app, "Odpojuji…"));
    assert!(!page.connections().contains("tajne-heslo"));
    // Zašedlé akce nic nedělají a připojit vault zatím nejde.
    click(&mut page.app, "Odpojit");
    assert!(page.app.prompt.is_none());
    page.hold(false);
    page.settle();
    assert!(!shows(&page.app, "Odpojuji…") && shows(&page.app, "Připojit WebDAV…"));
    let key = crate::secrets::vault_key("sync.password", &vault);
    assert_eq!(crate::secrets::lookup(&key), Ok(None));
}

#[cfg(unix)]
#[test]
fn a_secret_option_is_stored_in_the_background() {
    let mut page = Vaults::new("[jira]\nurl = \"https://jira.example.com\"\n");
    let config = |page: &Vaults| fs::read_to_string(page.dir.path().join("config/config.toml"));
    page.setting(SettingsMessage::Section("integration"));
    page.setting(SettingsMessage::Search("jira.token".into()));
    let stored = || crate::secrets::lookup("jira.token").unwrap();
    page.hold(true);
    page.setting(SettingsMessage::Draft("jira.token", "tajny-token".into()));
    page.setting(SettingsMessage::Commit("jira.token"));
    assert!(shows(&page.app, "Ukládám do klíčenky…"));
    // Zavřené Nastavení uložení nezruší.
    page.app.close_settings();
    assert!(page.app.settings.is_none());
    page.hold(false);
    page.settle();
    assert_eq!(stored().as_deref(), Some("tajny-token"));
    assert!(!config(&page).unwrap().contains("tajny-token"));
    // Klíčenka odmítne: do globálního souboru jde heslo jen se souhlasem.
    page.refuse("jira.token");
    let _ = page.app.update(Message::OpenSettings);
    page.setting(SettingsMessage::Draft("jira.token", "druhy-token".into()));
    page.setting(SettingsMessage::Commit("jira.token"));
    page.settle();
    assert!(!config(&page).unwrap().contains("druhy-token"));
    assert!(shows(&page.app, "Neukládat (Enter)"));
    click(&mut page.app, "Uložit čitelně");
    assert!(config(&page).unwrap().contains("druhy-token"));
    // Řádek volby není vidět, řekne to stavový řádek dialogu.
    let done = page.app.message();
    assert!(done.contains("v globálním config.toml"), "{done}");
    assert!(shows(&page.app, &done));
}

#[cfg(unix)]
#[test]
fn the_jira_token_is_read_in_the_background() {
    let mut page =
        Vaults::new("[jira]\nurl = \"https://jira.example.com\"\nemail = \"user@user.abc\"\n");
    crate::secrets::store("jira.token", "token", "tajny-token").unwrap();
    page.settle();
    page.hold(true);
    let view = page.app.jira_view("key: A-1");
    assert!(view.error.is_none() && view.note.is_some());
    let _ = page.app.update(Message::Tick(Instant::now()));
    assert!(page.app.jira_config().is_none() && page.app.jira_token_pending());
    page.hold(false);
    page.settle();
    let config = page.app.jira_config().unwrap().unwrap();
    assert_eq!(config.token, "tajny-token");
}

#[cfg(unix)]
#[test]
fn closing_the_application_asks_about_an_unsaved_connection() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault));
    page.fill(DAV, "tajne-heslo");
    // Zpět k úpravám.
    page.close();
    assert!(!page.exiting() && shows(&page.app, "Zahodit"));
    page.close();
    assert!(!page.exiting(), "dotaz už je na obrazovce");
    click(&mut page.app, "Zpět k úpravám");
    assert!(!page.exiting() && page.form_open());
    // Uložit, ale klíčenka odmítne: aplikace zůstane i s údaji.
    page.refuse("sync.password");
    page.close();
    click(&mut page.app, "Uložit (Enter)");
    page.settle();
    assert!(!page.exiting());
    assert!(shows(&page.app, "Uložit heslo čitelně do souboru?"));
    let _ = page.app.update(Message::PromptCancel);
    assert!(!page.exiting() && page.form_open());
    assert_eq!(page.connections(), "");
    // Uložit: konec přijde, až klíčenka odpoví.
    fs::remove_file(page.dir.path().join("fail")).unwrap();
    page.close();
    page.hold(true);
    click(&mut page.app, "Uložit (Enter)");
    assert!(!page.exiting());
    assert!(shows(&page.app, super::keyring::EXIT_WAITS));
    page.hold(false);
    page.settle();
    assert!(page.exiting());
    assert!(page.connections().contains(DAV));
}

#[cfg(unix)]
#[test]
fn an_unsaved_connection_can_be_thrown_away_when_closing() {
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    page.send(super::vaults::VaultsMessage::Connect(vault));
    page.fill(DAV, "tajne-heslo");
    page.close();
    click(&mut page.app, "Zahodit");
    assert!(page.exiting());
    assert_eq!(page.connections(), "");
}

#[cfg(unix)]
#[test]
fn closing_the_application_asks_about_unsaved_list_text() {
    use iced::widget::text_editor::Content;
    let mut page = Vaults::new("");
    page.setting(SettingsMessage::Section("editor"));
    let write = |page: &mut Vaults, text: &str| {
        *page.app.settings_blocks.get_mut("editor.rule").unwrap() = Content::with_text(text);
    };
    // Neplatný text uložit nejde: aplikace zůstane otevřená.
    write(&mut page, "[[neplatne");
    page.close();
    assert!(!page.exiting() && page.app.prompt.is_some());
    click(&mut page.app, "Uložit (Enter)");
    assert!(!page.exiting() && page.app.settings.is_some());
    write(&mut page, "# rozepsáno");
    page.close();
    click(&mut page.app, "Uložit (Enter)");
    assert!(page.exiting());
}

#[cfg(unix)]
#[test]
fn closing_waits_for_the_keyring_once() {
    let mut page = Vaults::new("");
    page.hold(true);
    page.setting(SettingsMessage::Draft("jira.token", "tajny-token".into()));
    page.setting(SettingsMessage::Commit("jira.token"));
    page.app.close_settings();
    page.close();
    assert!(!page.exiting());
    assert_eq!(page.app.notice.as_deref(), Some(super::keyring::EXIT_WAITS));
    page.hold(false);
    page.settle();
    assert!(page.exiting());

    // Zamčená klíčenka konec nezdrží napořád.
    page.app.keyring.exiting = false;
    let _ = page.app.update(Message::OpenSettings);
    page.hold(true);
    page.setting(SettingsMessage::Draft("jira.token", "druhy-token".into()));
    page.close();
    assert!(!page.exiting());
    page.close();
    assert!(page.exiting());
    page.hold(false);
    page.settle();
}

#[cfg(unix)]
#[test]
fn another_vault_waits_for_the_unsaved_connection() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    let (vault, other) = (page.vault("otevreny"), page.vault("druhy"));
    page.send(VaultsMessage::Connect(vault.clone()));
    page.fill(DAV, "tajne-heslo");
    let fresh = page.dir.path().join("novy");
    for message in [
        Message::OpenVault(other.clone()),
        Message::CreateVault(fresh.clone()),
        Message::OpenSampleVault,
    ] {
        let _ = page.app.update(message);
        assert!(shows(&page.app, "Zpět k úpravám"));
        let _ = page.app.update(Message::PromptCancel);
        assert!(page.form_open() && page.root() == vault);
    }
    assert!(!fresh.exists());
    let _ = page.app.update(Message::OpenVault(other.clone()));
    page.hold(true);
    click(&mut page.app, "Uložit (Enter)");
    assert_eq!(page.root(), vault, "čeká se na klíčenku");
    page.hold(false);
    page.settle();
    assert_eq!(page.root(), other);
    assert!(page.connections().contains(DAV));
}

#[cfg(unix)]
#[test]
fn an_invalid_connection_shows_an_error_and_writes_nothing() {
    use super::vaults::{FormEdit, VaultsMessage};
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault));
    page.fill("ftp://dav.example.com", "tajne-heslo");
    page.send(VaultsMessage::Save);
    assert!(shows(&page.app, "Adresa musí začínat https://."));
    // Úprava chybu zruší; špatný interval má vlastní.
    page.fill(DAV, "tajne-heslo");
    assert!(!shows(&page.app, "Adresa musí začínat https://."));
    page.send(VaultsMessage::Edit(FormEdit::Interval("často".into())));
    page.send(VaultsMessage::Save);
    assert!(shows(
        &page.app,
        "Interval musí být celé číslo minut od 0 do 1440."
    ));
    // Ověření neplatné adresy se na server nedostane.
    page.fill("http://dav.example.com/a", "tajne-heslo");
    click(&mut page.app, "Ověřit připojení");
    let refused = super::sync_connections::SyncTestOutcome::HttpRefused
        .verdict()
        .unwrap_err()
        .text;
    assert!(shows(&page.app, &refused));
    page.fill("", "tajne-heslo");
    assert!(!shows(&page.app, &refused));
    click(&mut page.app, "Ověřit připojení");
    assert!(shows(&page.app, "Zadej adresu složky na serveru WebDAV."));
    assert_eq!(page.connections(), "");
}

#[cfg(unix)]
#[test]
fn escape_closes_the_connection_form_before_settings() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault));
    assert!(!page.app.settings_navigable(), "šipky patří formuláři");
    press(&mut page.app, ESCAPE, false, true);
    let window = page.app.settings.as_ref().unwrap();
    assert!(window.vaults.form.is_none() && window.section == "vaults");
    assert!(page.app.settings_navigable());
    press(&mut page.app, ESCAPE, false, false);
    assert!(page.app.settings.is_none());
    assert_eq!(page.connections(), "");
}

#[cfg(unix)]
#[test]
fn the_shared_connection_is_taken_over_from_the_card() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new(&format!(
        "[sync]\nurl = \"{DAV}\"\nuser = \"user\"\npassword = \"tajne-heslo\"\n"
    ));
    // Druhý vault ho nabízí také; první v okně je otevřený.
    click(&mut page.app, "Použít společné připojení");
    page.settle();
    assert!(shows(&page.app, &format!("WebDAV: {DAV} · uživatel user")));
    // Tutéž složku na serveru druhý vault nedostane: údaje se otevřou k opravě.
    let other = page.vault("druhy");
    page.send(VaultsMessage::UseShared(other));
    assert!(shows(&page.app, "Adresa WebDAV"));
    assert!(!page.connections().contains("druhy"));
}

/// Které prvky mají klávesnici: jejich id, `None` = prvek bez id.
fn focused(live: &mut Live, app: &Samar) -> Vec<Option<iced::widget::Id>> {
    use std::sync::{Arc, Mutex};
    struct Focused(Arc<Mutex<Vec<Option<iced::widget::Id>>>>);
    impl Operation<()> for Focused {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
            operate(self);
        }
        fn focusable(
            &mut self,
            id: Option<&iced::widget::Id>,
            _bounds: iced::Rectangle,
            state: &mut dyn iced::advanced::widget::operation::Focusable,
        ) {
            if state.is_focused() {
                self.0.lock().unwrap().push(id.cloned());
            }
        }
    }
    let found = Arc::new(Mutex::new(Vec::new()));
    live.operate(app, Focused(Arc::clone(&found)));
    let found = found.lock().unwrap();
    found.clone()
}

#[cfg(unix)]
#[test]
fn tab_circles_only_inside_the_settings_dialog() {
    use super::focus_ring::DialogFocus;
    use super::focus_ring::stop_id;
    use super::settings::{field_id, search_id};
    use iced::advanced::widget::operation::focusable::focus;
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    page.send(super::vaults::VaultsMessage::Connect(vault));
    let mut live = Live::new();
    live.operate(&page.app, focus::<()>(search_id()));
    // Kolo dopředu: za posledním prvkem je zase první.
    let mut circle = vec![search_id()];
    loop {
        live.operate(&page.app, DialogFocus::step(false));
        let [Some(id)]: [Option<iced::widget::Id>; 1] = focused(&mut live, &page.app)
            .try_into()
            .expect("jeden fokus")
        else {
            panic!("prvek bez id");
        };
        if id == circle[0] {
            break;
        }
        assert!(!circle.contains(&id), "{id:?} dvakrát");
        circle.push(id);
    }
    // Pořadí čtení: navigace, hlavička, stránka; ve formuláři pole, přepínače i tlačítka.
    let expected = [
        search_id(),
        stop_id("nav", "vaults"),
        stop_id("close", ""),
        stop_id("vaults", "pick"),
        field_id("vaults.url"),
        field_id("vaults.user"),
        field_id("vaults.password"),
        stop_id("form", "Povolit nešifrované http://"),
        stop_id("form", "Šifrovat obsah souborů"),
        field_id("vaults.interval"),
        stop_id("form", "Přenášet i nastavení vaultu"),
        stop_id("form", "save"),
        stop_id("form", "test"),
        stop_id("form", "cancel"),
    ];
    let places: Vec<usize> = expected
        .iter()
        .map(|id| {
            let place = circle.iter().position(|seen| seen == id);
            place.unwrap_or_else(|| panic!("{id:?} v {circle:?}"))
        })
        .collect();
    assert!(places.is_sorted(), "{places:?}");
    // Navigace je jedna zastávka, ostatní oddíly jsou na šipkách.
    for id in ["general", "about"] {
        assert!(!circle.contains(&stop_id("nav", id)), "{id}");
    }
    // A zpátky z prvního na poslední.
    live.operate(&page.app, DialogFocus::step(true));
    assert_eq!(focused(&mut live, &page.app), [circle.last().cloned()]);
    // Pole pod dialogem klávesnici ztratí, pole dialogu ne.
    let filter = super::sidebar::tree_filter_id();
    live.operate(&page.app, focus::<()>(filter.clone()));
    assert_eq!(focused(&mut live, &page.app), [Some(filter)]);
    live.operate(&page.app, DialogFocus::keep());
    assert!(focused(&mut live, &page.app).is_empty());
    live.operate(&page.app, DialogFocus::step(false));
    live.operate(&page.app, DialogFocus::keep());
    assert_eq!(focused(&mut live, &page.app), [Some(search_id())]);
}

#[cfg(unix)]
#[test]
fn closing_settings_asks_about_an_unsaved_connection() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault.clone()));
    // Nezměněný formulář se neptá.
    press(&mut page.app, comma(), true, false);
    assert!(page.app.settings.is_none() && page.app.prompt.is_none());
    press(&mut page.app, comma(), true, false);
    page.send(VaultsMessage::Connect(vault));
    page.fill(DAV, "tajne-heslo");
    // Z jiné stránky se vrátí k formuláři.
    let _ = page
        .app
        .update(Message::Settings(SettingsMessage::Section("editor")));
    press(&mut page.app, comma(), true, false);
    assert!(shows(&page.app, "Připojení není uložené"));
    assert!(shows(&page.app, "Adresa WebDAV"));
    assert!(!format!("{:?}", page.app.prompt).contains("tajne-heslo"));
    click(&mut page.app, "Zpět k úpravám");
    assert!(page.form_open() && page.app.prompt.is_none());
    // Esc zavírá jen formulář, zeptá se také.
    press(&mut page.app, ESCAPE, false, false);
    click(&mut page.app, "Zahodit");
    assert!(!page.form_open() && page.app.settings.is_some());
    assert_eq!(page.connections(), "");
    // Uložit: Nastavení se zavře, až klíčenka odpoví.
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault));
    page.fill("ftp://dav.example.com", "tajne-heslo");
    press(&mut page.app, comma(), true, false);
    click(&mut page.app, "Uložit (Enter)");
    assert!(page.form_open(), "neplatná adresa zavření zastaví");
    assert!(shows(&page.app, "Adresa musí začínat https://."));
    page.fill(DAV, "tajne-heslo");
    press(&mut page.app, comma(), true, false);
    click(&mut page.app, "Uložit (Enter)");
    assert!(page.app.settings.is_some());
    page.settle();
    assert!(page.app.settings.is_none());
    assert!(page.connections().contains(DAV));
}

#[cfg(unix)]
#[test]
fn without_a_keyring_a_readable_password_needs_consent() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    *crate::secrets::TEST_TOOL.lock().unwrap() = None;
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault));
    page.fill(DAV, "tajne-heslo");
    page.save();
    assert!(shows(&page.app, "Uložit heslo čitelně do souboru?"));
    // Enter čitelné uložení odmítne, formulář zůstane i s chybou.
    press(&mut page.app, enter(), false, false);
    assert!(page.form_open() && page.app.prompt.is_none());
    assert!(shows(
        &page.app,
        "Připojení není uložené: heslo se nepodařilo uložit do klíčenky."
    ));
    assert_eq!(page.connections(), "");
    page.save();
    click(&mut page.app, "Uložit čitelně");
    page.settle();
    assert!(!page.form_open());
    assert!(page.connections().contains("tajne-heslo"));
}

/// Klávesa Enter.
fn enter() -> iced::keyboard::Key {
    iced::keyboard::Key::Named(Named::Enter)
}

/// Potvrdí otevřený dotaz na odpojení. Enter ho nepotvrdí, jen zruší.
#[cfg(unix)]
fn confirm_disconnect(page: &mut Vaults) {
    assert!(shows(&page.app, "Zrušit (Enter)"));
    assert_eq!(page.app.prompt_enter(), Some(super::PromptEnter::Cancel));
    let _ = page.app.update(Message::PromptSubmit);
}

#[cfg(unix)]
#[test]
fn a_locked_keyring_offers_to_try_again() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    let file = |page: &Vaults, name: &str| page.dir.path().join(name);
    let vault = page.vault("otevreny");
    fs::write(file(&page, "locked"), "").unwrap();
    page.send(VaultsMessage::Connect(vault));
    page.fill(DAV, "tajne-heslo");
    page.save();
    assert!(shows(&page.app, "Systémová klíčenka je zamčená"));
    assert!(shows(&page.app, "Uložit čitelně do souboru") && shows(&page.app, "Neukládat"));
    // Enter to jen zkusí znovu; odmítnuté odemčení se zeptá zase.
    press(&mut page.app, enter(), false, false);
    page.settle();
    assert!(shows(&page.app, "Zkusit znovu (Enter)"));
    assert_eq!(page.connections(), "");
    click(&mut page.app, "Neukládat");
    assert!(shows(
        &page.app,
        "Připojení není uložené: systémová klíčenka je zamčená."
    ));
    page.save();
    fs::write(file(&page, "accept"), "").unwrap();
    press(&mut page.app, enter(), false, false);
    page.settle();
    assert!(!page.form_open() && page.connections().contains(DAV));
    assert!(!page.connections().contains("tajne-heslo"));
    assert!(shows(&page.app, "Heslo: uložené v klíčence"));

    // Karta: zamčená klíčenka není chybějící heslo a sama o odemčení nežádá.
    fs::write(file(&page, "locked"), "").unwrap();
    page.setting(SettingsMessage::Section("vaults"));
    page.settle();
    let locked = "Heslo: nejde zjistit, systémová klíčenka je zamčená.";
    assert!(shows(&page.app, locked));
    assert!(file(&page, "locked").exists());
    fs::remove_file(file(&page, "accept")).unwrap();
    click(&mut page.app, "Zkusit znovu");
    page.settle();
    assert!(shows(&page.app, locked), "uživatel odemčení odmítl");
    fs::write(file(&page, "accept"), "").unwrap();
    click(&mut page.app, "Zkusit znovu");
    page.settle();
    assert!(shows(&page.app, "Heslo: uložené v klíčence"));
    assert!(!shows(&page.app, "Zkusit znovu"));
}

/// Zamkne klíčenku; `accept` = uživatel ji na výzvu odemkne.
#[cfg(unix)]
fn lock(page: &Vaults, accept: bool) {
    let dir = page.dir.path();
    fs::write(dir.join("locked"), "").unwrap();
    if accept {
        fs::write(dir.join("accept"), "").unwrap();
    } else {
        let _ = fs::remove_file(dir.join("accept"));
    }
}

#[cfg(unix)]
#[test]
fn a_secret_option_is_never_readable_without_consent() {
    use super::settings::field_id;
    let mut page = Vaults::new("[jira]\nurl = \"https://jira.example.com\"\n");
    let mut live = Live::new();
    let config =
        |page: &Vaults| fs::read_to_string(page.dir.path().join("config/config.toml")).unwrap();
    let before = config(&page);
    page.setting(SettingsMessage::Section("integration"));
    page.setting(SettingsMessage::Search("jira.token".into()));
    let field = field_id("jira.token");
    let type_it = |live: &mut Live, page: &mut Vaults| {
        live.tab_to(&mut page.app, &field);
        page.setting(SettingsMessage::Draft("jira.token", "tajny-token".into()));
        live.named(&mut page.app, Named::Enter);
        wait(live, &mut page.app);
    };
    lock(&page, false);
    type_it(&mut live, &mut page);
    assert!(shows(&page.app, "Systémová klíčenka je zamčená"));
    assert!(shows(&page.app, crate::secrets::UNLOCK_HINT));
    assert!(shows(&page.app, "Uložit čitelně do souboru") && shows(&page.app, "Neukládat"));
    assert_eq!(config(&page), before);
    // Enter jen zkusí klíčenku znovu, zavření okna dotaz neobejde.
    press(&mut page.app, enter(), false, false);
    page.settle();
    assert!(shows(&page.app, "Zkusit znovu (Enter)"));
    page.close();
    assert!(!page.exiting() && page.app.prompt.is_some());
    // Neukládat: napsaná hodnota zmizí a pole má zase klávesnici.
    live.send(&mut page.app, Message::PromptCancel);
    assert_eq!(config(&page), before);
    let window = page.app.settings.as_ref().unwrap();
    assert!(!window.drafts.contains_key("jira.token") && page.app.prompt.is_none());
    assert!(shows(
        &page.app,
        "Nová hodnota není uložená: systémová klíčenka je zamčená."
    ));
    assert_eq!(focused(&mut live, &page.app), [Some(field.clone())]);
    // Odemčení při novém pokusu hodnotu uloží do klíčenky.
    type_it(&mut live, &mut page);
    lock(&page, true);
    live.send(&mut page.app, Message::PromptRetry);
    wait(&mut live, &mut page.app);
    assert!(page.app.prompt.is_none());
    assert_eq!(focused(&mut live, &page.app), [Some(field.clone())]);
    assert_eq!(config(&page), before);
    let stored = || crate::secrets::lookup("jira.token");
    assert_eq!(stored(), Ok(Some("tajny-token".to_owned())));
    // Mazání se zamčenou klíčenkou nezmizí potichu, po odemčení projde.
    lock(&page, false);
    page.setting(SettingsMessage::Reset("jira.token"));
    let _ = page.app.update(Message::PromptSubmit);
    page.settle();
    assert!(shows(
        &page.app,
        "Hodnota v klíčence zůstala, protože klíčenka je zamčená. Odemkni ji a zkus to znovu."
    ));
    lock(&page, true);
    page.setting(SettingsMessage::Reset("jira.token"));
    let _ = page.app.update(Message::PromptSubmit);
    page.settle();
    assert_eq!(stored(), Ok(None));
    // Čitelně jen s výslovným souhlasem.
    lock(&page, false);
    type_it(&mut live, &mut page);
    click(&mut page.app, "Uložit čitelně do souboru");
    assert!(config(&page).contains("tajny-token"));
}

#[cfg(unix)]
#[test]
fn the_question_about_a_secret_option_waits_for_other_dialogs() {
    let mut page = Vaults::new("");
    let config =
        |page: &Vaults| fs::read_to_string(page.dir.path().join("config/config.toml")).unwrap();
    lock(&page, false);
    page.setting(SettingsMessage::Draft("jira.token", "tajny-token".into()));
    page.setting(SettingsMessage::Commit("jira.token"));
    page.app.close_settings();
    let _ = page.app.update(Message::NewEntry(true));
    assert!(page.app.prompt.is_some());
    page.settle();
    assert!(!shows(&page.app, "Systémová klíčenka je zamčená"));
    assert!(page.app.sync_tick().is_some(), "dotaz ještě přijde");
    let _ = page.app.update(Message::PromptCancel);
    let _ = page.app.update(Message::Tick(Instant::now()));
    assert!(shows(&page.app, "Systémová klíčenka je zamčená"));
    press(&mut page.app, ESCAPE, false, false);
    assert!(page.app.prompt.is_none() && !config(&page).contains("tajny-token"));
    let notice = page.app.notice.clone().unwrap();
    assert!(notice.contains("Nová hodnota není uložená"), "{notice}");
}

#[cfg(unix)]
const LEFT: &str =
    "Připojení je odpojené, ale heslo v klíčence zůstalo, protože klíčenka je zamčená.";

/// Připojí otevřený vault a odpojí ho se zamčenou klíčenkou. Vrátí klíč jeho hesla.
#[cfg(unix)]
fn disconnect_locked(page: &mut Vaults) -> String {
    page.app.ui_state_path = Some(page.dir.path().join("ui-state.toml"));
    page.connect();
    let key = crate::secrets::vault_key("sync.password", &page.vault("otevreny"));
    assert!(crate::secrets::lookup(&key).unwrap().is_some());
    lock(page, false);
    click(&mut page.app, "Odpojit");
    confirm_disconnect(page);
    page.settle();
    assert!(shows(&page.app, "Připojit WebDAV…"));
    assert!(shows(&page.app, LEFT));
    key
}

/// Je záznam ve falešné klíčence? Na zámek nehledí.
#[cfg(unix)]
fn in_keyring(page: &Vaults, key: &str) -> bool {
    page.dir.path().join("store").join(key).exists()
}

#[cfg(unix)]
#[test]
fn a_password_left_in_a_locked_keyring_is_told_and_deleted_later() {
    use super::focus_ring::stop_id;
    let mut page = Vaults::new("");
    let mut live = Live::new();
    let key = disconnect_locked(&mut page);
    let state = |page: &Vaults| fs::read_to_string(page.dir.path().join("ui-state.toml")).unwrap();
    assert!(state(&page).contains(&key) && !state(&page).contains("tajne-heslo"));
    // Odmítnuté odemčení nic nezmění.
    click(&mut page.app, "Smazat heslo");
    assert!(shows(&page.app, "Mažu heslo z klíčenky…"));
    page.settle();
    assert!(shows(&page.app, LEFT) && in_keyring(&page, &key));
    // Po restartu o heslu aplikace pořád ví.
    page.app.keyring = super::keyring::Keyring::default();
    page.setting(SettingsMessage::Section("vaults"));
    assert!(shows(&page.app, LEFT));
    // Klávesnicí, s odemčením.
    lock(&page, true);
    let vault = page.vault("otevreny");
    live.tab_to(&mut page.app, &stop_id("vault-clean", vault.display()));
    live.named(&mut page.app, Named::Enter);
    wait(&mut live, &mut page.app);
    assert!(!in_keyring(&page, &key) && !state(&page).contains(&key));
    assert!(!shows(&page.app, LEFT) && !shows(&page.app, "Smazat heslo"));
    assert!(shows(&page.app, "Heslo je z klíčenky smazané."));
    let connect = stop_id("vault-connect", vault.display());
    assert_eq!(focused(&mut live, &page.app), [Some(connect)]);
}

#[cfg(unix)]
#[test]
fn the_next_use_of_the_keyring_deletes_the_left_password() {
    let mut page = Vaults::new("");
    let key = disconnect_locked(&mut page);
    // Vault mezitím ze seznamu zmizel, o heslu se ví dál.
    let open = page.vault("otevreny");
    let _ = page.app.update(Message::OpenVault(page.vault("druhy")));
    let _ = page.app.update(Message::OpenSettings);
    page.app.confirm_forget(&open);
    page.setting(SettingsMessage::Section("vaults"));
    assert!(shows(&page.app, LEFT) && shows(&page.app, "Vault „otevreny“"));
    // Uložení jiného hesla klíčenku odemklo.
    lock(&page, true);
    page.setting(SettingsMessage::Draft("jira.token", "tajny-token".into()));
    page.setting(SettingsMessage::Commit("jira.token"));
    page.settle();
    assert!(!in_keyring(&page, &key) && in_keyring(&page, "jira.token"));
    assert!(!shows(&page.app, LEFT));
}

#[cfg(unix)]
#[test]
fn connecting_again_cleans_up_but_keeps_the_new_password() {
    let mut page = Vaults::new("");
    let key = disconnect_locked(&mut page);
    // Heslo k šifrování z dřívějška, na které nové připojení neodkazuje.
    let old = crate::secrets::vault_slot_key("sync.passphrase", &page.vault("otevreny"), 0);
    fs::write(page.dir.path().join("store").join(&old), "stare").unwrap();
    lock(&page, true);
    page.connect();
    assert!(page.connections().contains(DAV));
    let password = crate::secrets::lookup(&key).unwrap();
    assert_eq!(password.as_deref(), Some("tajne-heslo"));
    assert!(!in_keyring(&page, &old));
    let state = fs::read_to_string(page.dir.path().join("ui-state.toml")).unwrap();
    assert!(!state.contains("sync.pass"), "{state}");
    assert!(shows(&page.app, "Heslo: uložené v klíčence"));
}

#[cfg(unix)]
#[test]
fn trying_again_unlocks_even_when_the_password_is_missing() {
    let mut page = Vaults::new("");
    page.connect();
    let key = crate::secrets::vault_key("sync.password", &page.vault("otevreny"));
    fs::remove_file(page.dir.path().join("store").join(&key)).unwrap();
    lock(&page, false);
    page.setting(SettingsMessage::Section("vaults"));
    page.settle();
    assert!(shows(&page.app, crate::secrets::UNLOCK_HINT));
    // Samotné hledání chybějícího hesla by o odemčení nepožádalo a karta by zůstala u zámku.
    lock(&page, true);
    click(&mut page.app, "Zkusit znovu");
    page.settle();
    assert!(shows(&page.app, "Heslo: není uložené"));
    assert!(!shows(&page.app, "Zkusit znovu"));
}

#[cfg(unix)]
#[test]
fn a_test_with_a_locked_keyring_does_not_blame_the_password() {
    use super::sync_connections::tests::answering;
    use super::vaults::{FormEdit, VaultsMessage};
    let mut page = Vaults::new("");
    let mut live = Live::new();
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault.clone()));
    page.fill(&answering("207 Multi-Status"), "tajne-heslo");
    page.send(VaultsMessage::Edit(FormEdit::AllowHttp(true)));
    page.save();
    fs::write(page.dir.path().join("locked"), "").unwrap();
    page.send(VaultsMessage::Connect(vault));
    page.setting(SettingsMessage::Section("vaults"));
    page.send(VaultsMessage::Test);
    wait(&mut live, &mut page.app);
    assert!(shows(
        &page.app,
        "Systémová klíčenka je zamčená. Uložené heslo z ní nejde přečíst, odemkni ji a zkus to znovu."
    ));
    assert!(shows(
        &page.app,
        "Heslo: nejde zjistit, systémová klíčenka je zamčená."
    ));
    // Ověření klíčenku odemklo: karta stav hesla hned opraví.
    fs::write(page.dir.path().join("accept"), "").unwrap();
    page.send(VaultsMessage::Test);
    wait(&mut live, &mut page.app);
    assert!(shows(&page.app, "Připojení funguje."));
    assert!(shows(&page.app, "Heslo: uložené v klíčence"));
}

#[cfg(unix)]
#[test]
fn a_readable_password_moves_to_the_keyring_on_save_and_never_during_a_run() {
    use super::vaults::{FormEdit, VaultsMessage};
    let mut page = Vaults::new("[modules]\nsync = true\n");
    let mut live = Live::new();
    // Heslo zůstalo čitelně v souboru, klíčenka tehdy nebyla.
    let tool = crate::secrets::TEST_TOOL.lock().unwrap().take();
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault.clone()));
    // Na portu 1 nic neposlouchá: běh skončí chybou.
    page.fill("http://127.0.0.1:1/dav", "tajne-heslo");
    page.send(VaultsMessage::Edit(FormEdit::AllowHttp(true)));
    page.save();
    click(&mut page.app, "Uložit čitelně");
    page.settle();
    let plain = "Heslo: uložené čitelně v souboru nastavení aplikace";
    assert!(shows(&page.app, plain));
    *crate::secrets::TEST_TOOL.lock().unwrap() = tool;
    let mut run = |page: &mut Vaults| {
        page.send(VaultsMessage::Sync);
        assert!(page.app.sync_running());
        let deadline = Instant::now() + Duration::from_secs(20);
        while page.app.sync_running() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
            live.send(&mut page.app, Message::Tick(Instant::now()));
        }
        page.settle();
    };
    // Klíčenka je zpátky, běh ale čitelné heslo jen použije: o přesun se nepokouší, klíčenka by
    // se jinak ptala při každém.
    run(&mut page);
    assert!(page.connections().contains("tajne-heslo"));
    assert!(shows(&page.app, plain));
    // Přesune ho až uložení připojení; karta stav hesla hned opraví.
    page.send(VaultsMessage::Connect(vault));
    page.save();
    assert!(!page.connections().contains("tajne-heslo"));
    assert!(!shows(&page.app, plain) && shows(&page.app, "Heslo: uložené v klíčence"));
    // Zamčená klíčenka není chybějící ani špatné heslo.
    fs::write(page.dir.path().join("locked"), "").unwrap();
    run(&mut page);
    let (status, failed) = page.app.sync_status().unwrap();
    assert!(failed && status.contains("klíčenka je zamčená"), "{status}");
}

#[test]
fn navigation_items_are_as_wide_as_the_search() {
    use super::focus_ring::stop_id;
    let (_dir, app) = settings_in("editor");
    let mut live = Live::new();
    let mut place = |id| {
        let bounds = bounds_of(&mut live, &app, id).expect("prvek");
        (bounds.x, bounds.width)
    };
    let search = place(super::settings::search_id());
    assert_eq!(place(stop_id("nav", "editor")), search);
    assert_eq!(place(stop_id("nav", "about")), search);
}

#[cfg(unix)]
#[test]
fn dialogs_over_settings_are_in_the_middle() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    let other = page.vault("druhy");
    page.send(VaultsMessage::Forget(other));
    let mut live = Live::new();
    let question = live
        .visible(&page.app, "Odebrat vault „druhy“ ze seznamu?")
        .expect("dotaz");
    let confirm = live
        .visible(&page.app, "Odebrat (Enter)")
        .expect("tlačítko");
    let middle = (question.y + confirm.y + confirm.height) / 2.0;
    assert!((middle - WINDOW.height / 2.0).abs() < 40.0, "{middle}");
}

#[test]
fn the_theme_of_all_vaults_is_set_like_any_other_option() {
    let (dir, mut app) = settings_in("appearance");
    app.global_config = Some(dir.path().join("spolecne/config.toml"));
    let _ = app.open_vault(dir.path());
    let own = dir.path().join(".samar/theme.toml");
    let _ = app.update(Message::Settings(SettingsMessage::Scope(
        super::settings::Scope::Global,
    )));
    assert!(!shows(&app, "Nastaveno pro všechny vaulty"));
    click(&mut app, "Dark");
    assert!(!own.exists());
    let shared = fs::read_to_string(dir.path().join("spolecne/theme.toml")).unwrap();
    assert!(shared.contains("preset = \"dark\""), "{shared}");
    assert!(shows(&app, "Nastaveno pro všechny vaulty"));
    assert!(app.theme.colors.is_dark());
    let _ = app.update(Message::Settings(SettingsMessage::Scope(
        super::settings::Scope::Vault,
    )));
    assert!(shows(&app, "Ze společného nastavení"));
}

/// Hodnota v textovém poli volby `key`, jak ji okno ukazuje.
fn field_text(app: &Samar, key: &'static str) -> String {
    let id = super::settings::field_id(key);
    let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
    let mut found = None;
    let _ = ui.find(|candidate: Candidate<'_>| match candidate {
        Candidate::TextInput {
            id: seen, state, ..
        } if seen == Some(&id) => {
            found = Some(state.text().to_owned());
            Some(Target::from(candidate))
        }
        _ => None,
    });
    found.expect("pole volby")
}

#[test]
fn settings_are_operated_without_a_mouse() {
    use super::focus_ring::stop_id;
    use super::settings::field_id;
    let (dir, mut app) = settings_in("editor");
    let config = || fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap_or_default();
    let mut live = Live::new();
    let app = &mut app;
    // Přepínač: mezerník i Enter, fokus na něm zůstane.
    let wrap = field_id("editor.wrap");
    live.tab_to(app, &wrap);
    live.named(app, Named::Space);
    assert!(config().contains("wrap = false"), "{}", config());
    assert_eq!(focused(&mut live, app), [Some(wrap.clone())]);
    live.named(app, Named::Enter);
    assert!(config().contains("wrap = true"), "{}", config());
    live.named(app, Named::Space);
    // Vrácení výchozí hodnoty odkaz odebere, fokus přejde na volbu.
    live.tab_to(app, &stop_id("reset", "editor.wrap"));
    live.named(app, Named::Enter);
    assert!(!config().contains("wrap"), "{}", config());
    assert_eq!(focused(&mut live, app), [Some(wrap)]);
    // Šipky na stránce oddíl nepřepnou.
    live.named(app, Named::ArrowDown);
    assert_eq!(app.settings.as_ref().unwrap().section, "editor");
    // V navigaci ano a fokus jde s nimi.
    live.tab_to(app, &stop_id("nav", "editor"));
    live.named(app, Named::ArrowDown);
    assert_eq!(app.settings.as_ref().unwrap().section, "files");
    assert_eq!(focused(&mut live, app), [Some(stop_id("nav", "files"))]);
    // Výběr složky hledá psaním, mezera v něm nic nepotvrdí; co v nabídce není, jde napsat.
    let before = config();
    live.tab_to(app, &field_id("attachments.folder"));
    live.named(app, Named::Enter);
    for letter in ["m", "é", " ", "o", "x"] {
        let letter = iced::keyboard::Key::Character(letter.into());
        live.key(app, letter, Modifiers::empty());
    }
    live.named(app, Named::Backspace);
    assert_eq!(config(), before);
    live.named(app, Named::Enter);
    assert!(config().contains("folder = \"mé o\""), "{}", config());
    // První položka je prázdná hodnota: vrátí výchozí.
    live.named(app, Named::Enter);
    live.named(app, Named::Home);
    live.named(app, Named::ArrowDown);
    live.named(app, Named::Enter);
    assert!(!config().contains("mé o"), "{}", config());
    // Křížek.
    live.tab_to(app, &stop_id("close", ""));
    live.named(app, Named::Enter);
    assert!(app.settings.is_none());
}

#[test]
fn segments_modules_and_shortcuts_work_from_the_keyboard() {
    use super::focus_ring::stop_id;
    use super::settings::field_id;
    let (dir, mut app) = settings_in("appearance");
    let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap_or_default();
    let mut live = Live::new();
    let app = &mut app;
    live.tab_to(app, &field_id("theme.preset"));
    live.named(app, Named::ArrowRight);
    let theme = read(".samar/theme.toml");
    assert!(theme.contains("preset = \"dark\""), "{theme}");
    live.named(app, Named::ArrowLeft);
    let theme = read(".samar/theme.toml");
    assert!(theme.contains("preset = \"default\""), "{theme}");

    // Modul: hlavička rozbalí volby, přepínač ho vypne; segmenty mění šipky.
    let tasks = super::modules::TASKS;
    let page = Message::Settings(SettingsMessage::Section(first_group()));
    live.send(app, page);
    live.tab_to(app, &stop_id("module", tasks));
    live.named(app, Named::Space);
    assert!(app.settings_memory.expanded.contains(tasks));
    live.tab_to(app, &field_id("tasks.recurrence-position"));
    live.named(app, Named::ArrowRight);
    let config = read(".samar/config.toml");
    assert!(
        config.contains("recurrence-position = \"below\""),
        "{config}"
    );
    // Vypnutí modulu se závislými se zeptá; Tab a šipky projdou tlačítka dotazu.
    live.tab_to(app, &stop_id("switch", tasks));
    live.named(app, Named::Space);
    assert!(app.prompt.is_some());
    assert!(
        focused(&mut live, app).is_empty(),
        "pod dotazem nic fokus nemá"
    );
    live.named(app, Named::Tab);
    live.named(app, Named::ArrowRight);
    assert_eq!(focused(&mut live, app).len(), 1);
    live.named(app, Named::Enter);
    assert!(app.prompt.is_none() && app.module_on(tasks), "Zrušit");
    assert_eq!(focused(&mut live, app), [Some(stop_id("switch", tasks))]);
    live.named(app, Named::Space);
    live.named(app, Named::Enter);
    assert!(app.prompt.is_none() && !app.module_on(tasks), "Vypnout");

    // Enter, který nahrávání spustil, se nenahraje; další stisk ano.
    live.send(app, Message::Settings(SettingsMessage::Section("keys")));
    live.tab_to(app, &field_id("find"));
    live.named(app, Named::Enter);
    assert_eq!(app.settings.as_ref().unwrap().recording, Some("find"));
    let combo = |key: &str| iced::keyboard::Key::Character(key.into());
    live.key(app, combo("y"), Modifiers::CTRL | Modifiers::SHIFT);
    let shortcut = |app: &Samar| app.effective_shortcuts().0.get("find").cloned();
    assert_eq!(shortcut(app).as_deref(), Some("Ctrl+Shift+Y"));
    // Fokus zůstal na zkratce; obsazenou zkratku jde z klávesnice potvrdit.
    assert_eq!(focused(&mut live, app), [Some(field_id("find"))]);
    live.named(app, Named::Enter);
    live.key(app, combo("k"), Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(shortcut(app).as_deref(), Some("Ctrl+Shift+Y"));
    live.tab_to(app, &stop_id("key-force", "find"));
    live.named(app, Named::Enter);
    assert_eq!(shortcut(app).as_deref(), Some("Ctrl+Shift+K"));
}

#[test]
fn a_focused_control_is_scrolled_into_view() {
    use std::sync::{Arc, Mutex};
    /// Prvek s fokusem a posuvná plocha stránky, jak jsou vidět v okně.
    #[derive(Default)]
    struct Place {
        offset: f32,
        view: iced::Rectangle,
        found: Arc<Mutex<Option<(iced::Rectangle, iced::Rectangle, f32)>>>,
    }
    impl Operation<()> for Place {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
            operate(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            _content_bounds: iced::Rectangle,
            translation: iced::Vector,
            _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            if id == Some(&super::settings::settings_body_id()) {
                (self.view, self.offset) = (bounds, translation.y);
            }
        }
        fn focusable(
            &mut self,
            _id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            state: &mut dyn iced::advanced::widget::operation::Focusable,
        ) {
            if state.is_focused() {
                *self.found.lock().unwrap() = Some((bounds, self.view, self.offset));
            }
        }
    }
    let (_dir, mut app) = settings_in("keys");
    let mut live = Live::new();
    // Zpět z ničeho = poslední prvek stránky, pak je na řadě zase první.
    let tab = || iced::keyboard::Key::Named(Named::Tab);
    live.key(&mut app, tab(), Modifiers::SHIFT);
    let place = Place::default();
    let found = Arc::clone(&place.found);
    live.operate(&app, place);
    let (bounds, view, offset) = found.lock().unwrap().expect("prvek s fokusem");
    assert!(bounds.y > view.y + view.height, "stránka je delší než okno");
    let top = bounds.y - offset;
    assert!(
        top >= view.y && top + bounds.height <= view.y + view.height,
        "{bounds:?} {view:?} {offset}"
    );
}

#[test]
fn autosave_delay_is_entered_in_seconds() {
    use super::settings::field_id;
    const KEY: &str = "editor.autosave-delay";
    let (dir, mut app) = settings_in("editor");
    let config = || fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap_or_default();
    let mut live = Live::new();
    let app = &mut app;
    assert_eq!(field_text(app, KEY), "1");
    // Šipka v poli = krok 0,5 s.
    live.tab_to(app, &field_id(KEY));
    live.named(app, Named::ArrowUp);
    assert!(config().contains("autosave-delay = 1500"), "{}", config());
    assert_eq!(field_text(app, KEY), "1,5");
    live.named(app, Named::ArrowDown);
    assert!(config().contains("autosave-delay = 1000"), "{}", config());
    let commit = |live: &mut Live, app: &mut Samar, text: &str| {
        let draft = SettingsMessage::Draft(KEY, text.to_owned());
        live.send(app, Message::Settings(draft));
        live.send(app, Message::Settings(SettingsMessage::Commit(KEY)));
    };
    for text in ["2,5", "2.5"] {
        commit(&mut live, app, "1");
        commit(&mut live, app, text);
        assert!(config().contains("autosave-delay = 2500"), "{}", config());
    }
    for text in ["0,1", "61", "nula"] {
        commit(&mut live, app, text);
        assert!(app.settings.as_ref().unwrap().errors.contains_key(KEY));
        assert!(config().contains("autosave-delay = 2500"), "{}", config());
    }
}

#[cfg(unix)]
#[test]
fn the_scope_is_chosen_from_the_keyboard_and_escape_only_closes_the_list() {
    use super::focus_ring::stop_id;
    use super::settings::Scope;
    let mut page = Vaults::new("");
    let mut live = Live::new();
    let app = &mut page.app;
    live.send(app, Message::Settings(SettingsMessage::Section("general")));
    let scope = |app: &Samar| app.settings.as_ref().expect("Nastavení").scope.clone();
    let picker = stop_id("scope", "");
    live.tab_to(app, &picker);
    live.named(app, Named::Enter);
    live.named(app, Named::ArrowDown);
    live.named(app, Named::Escape);
    assert_eq!(scope(app), Scope::Vault, "Esc nic nevybere");
    assert_eq!(focused(&mut live, app), [Some(picker.clone())]);
    // Tab otevřenou nabídku také jen zavře.
    live.named(app, Named::Space);
    live.named(app, Named::ArrowDown);
    live.named(app, Named::Tab);
    assert_eq!(scope(app), Scope::Vault);
    live.tab_to(app, &picker);
    // Šipka dolů otevře, další vybírají, Enter potvrdí.
    live.named(app, Named::ArrowDown);
    live.named(app, Named::ArrowDown);
    live.named(app, Named::Enter);
    let chosen = scope(app);
    assert_ne!(chosen, Scope::Vault);
    live.named(app, Named::Enter);
    live.named(app, Named::Home);
    live.named(app, Named::Enter);
    assert_eq!(scope(app), Scope::Vault);
    // Zavřená nabídka: Esc už zavře Nastavení.
    live.named(app, Named::Escape);
    assert!(app.settings.is_none());
}

#[cfg(unix)]
#[test]
fn a_vault_is_connected_and_forgotten_from_the_keyboard() {
    use super::focus_ring::stop_id;
    let mut page = Vaults::new("");
    let mut live = Live::new();
    let vault = page.vault("otevreny");
    let connect = stop_id("vault-connect", vault.display());
    live.tab_to(&mut page.app, &connect);
    live.named(&mut page.app, Named::Enter);
    assert!(page.form_open());
    let url = super::settings::field_id("vaults.url");
    assert_eq!(focused(&mut live, &page.app), [Some(url)]);
    // Esc formulář zavře a fokus vrátí na tlačítko.
    live.named(&mut page.app, Named::Escape);
    assert!(!page.form_open());
    assert_eq!(focused(&mut live, &page.app), [Some(connect.clone())]);
    live.named(&mut page.app, Named::Enter);
    page.fill(DAV, "tajne-heslo");
    let http = stop_id("form", "Povolit nešifrované http://");
    live.tab_to(&mut page.app, &http);
    live.named(&mut page.app, Named::Space);
    live.tab_to(&mut page.app, &stop_id("form", "save"));
    live.named(&mut page.app, Named::Enter);
    let deadline = Instant::now() + Duration::from_secs(20);
    while page.app.sync_saving() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        live.send(&mut page.app, Message::Tick(Instant::now()));
    }
    assert!(!page.form_open());
    let saved = page.connections();
    assert!(
        saved.contains(DAV) && saved.contains("allow-http = true"),
        "{saved}"
    );
    assert_eq!(focused(&mut live, &page.app), [Some(connect)]);

    // Dotaz: Tab dojde na „Zrušit“ a fokus se vrátí na odkaz, ze kterého vznikl.
    let other = page.vault("druhy");
    let forget = stop_id("vault-forget", other.display());
    live.tab_to(&mut page.app, &forget);
    live.named(&mut page.app, Named::Enter);
    assert!(page.app.prompt.is_some());
    live.named(&mut page.app, Named::Tab);
    live.named(&mut page.app, Named::Tab);
    live.named(&mut page.app, Named::Enter);
    assert!(page.app.prompt.is_none() && shows(&page.app, "druhy"));
    assert_eq!(focused(&mut live, &page.app), [Some(forget)]);
    // Bez fokusu v dotazu platí Enter jako dřív.
    live.named(&mut page.app, Named::Enter);
    live.named(&mut page.app, Named::Enter);
    assert!(page.app.prompt.is_none() && !shows(&page.app, "druhy"));
}

#[test]
fn a_click_moves_the_keyboard_focus() {
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    let at = live
        .visible(&app, "Soubory a odkazy")
        .expect("oddíl")
        .center();
    live.click(&mut app, at);
    let files = super::focus_ring::stop_id("nav", "files");
    assert_eq!(focused(&mut live, &app), [Some(files.clone())]);
    assert_eq!(app.settings.as_ref().unwrap().ring.at, Some(files));
}

/// Meze prvku `id`, který umí mít klávesnici.
fn bounds_of(live: &mut Live, app: &Samar, id: iced::widget::Id) -> Option<iced::Rectangle> {
    use std::sync::{Arc, Mutex};
    struct Find(iced::widget::Id, Arc<Mutex<Option<iced::Rectangle>>>);
    impl Operation<()> for Find {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
            operate(self);
        }
        fn focusable(
            &mut self,
            id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            _state: &mut dyn iced::advanced::widget::operation::Focusable,
        ) {
            if id == Some(&self.0) {
                *self.1.lock().unwrap() = Some(bounds);
            }
        }
    }
    let found = Arc::new(Mutex::new(None));
    live.operate(app, Find(id, Arc::clone(&found)));
    let found = found.lock().unwrap();
    *found
}

/// Dočká se klíčenky a ověření i s úlohami, které z nich vzejdou.
fn wait(live: &mut Live, app: &mut Samar) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while (app.keyring_busy() || app.sync_testing()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        live.send(app, Message::Tick(Instant::now()));
    }
    assert!(!app.keyring_busy() && !app.sync_testing());
}

#[cfg(unix)]
#[test]
fn the_focus_stays_with_the_action_on_the_vaults_page() {
    use super::focus_ring::stop_id;
    use super::settings::field_id;
    use super::sync_connections::tests::answering;
    use super::vaults::{FormEdit, VaultsMessage};
    let mut page = Vaults::new("");
    let mut live = Live::new();
    let vault = page.vault("otevreny");
    let connect = stop_id("vault-connect", vault.display());
    let (save, test) = (stop_id("form", "save"), stop_id("form", "test"));
    live.tab_to(&mut page.app, &connect);
    live.named(&mut page.app, Named::Enter);
    // Ověření: tlačítko je po dobu běhu zašedlé, fokus mu zůstane.
    page.fill(&answering("207 Multi-Status"), "tajne-heslo");
    page.send(VaultsMessage::Edit(FormEdit::AllowHttp(true)));
    live.tab_to(&mut page.app, &test);
    live.named(&mut page.app, Named::Enter);
    assert!(page.app.sync_testing());
    assert_eq!(focused(&mut live, &page.app), [Some(test.clone())]);
    live.named(&mut page.app, Named::Enter);
    wait(&mut live, &mut page.app);
    assert!(shows(&page.app, "Připojení funguje."));
    assert_eq!(focused(&mut live, &page.app), [Some(test.clone())]);
    // Odmítnuté přihlášení: fokus dostane pole Heslo.
    page.send(VaultsMessage::Edit(FormEdit::Url(answering(
        "401 Unauthorized",
    ))));
    live.tab_to(&mut page.app, &test);
    live.named(&mut page.app, Named::Enter);
    wait(&mut live, &mut page.app);
    let state = page.app.sync_test_state(&vault);
    assert!(
        shows(&page.app, "Server odmítl uživatele nebo heslo."),
        "{state:?}"
    );
    let password = field_id("vaults.password");
    assert_eq!(focused(&mut live, &page.app), [Some(password)]);
    // Klíčenka heslo nepřevzala a čitelné uložení uživatel odmítl: fokus na „Uložit“.
    page.fill(DAV, "tajne-heslo");
    page.refuse("sync.password");
    live.tab_to(&mut page.app, &save);
    live.named(&mut page.app, Named::Enter);
    wait(&mut live, &mut page.app);
    assert!(shows(&page.app, "Uložit heslo čitelně do souboru?"));
    live.named(&mut page.app, Named::Enter);
    assert!(page.form_open() && page.app.prompt.is_none());
    assert_eq!(focused(&mut live, &page.app), [Some(save.clone())]);
    // Uložit, pak odpojit: fokus na „Připojit WebDAV…“ téhož vaultu.
    fs::remove_file(page.dir.path().join("fail")).unwrap();
    live.named(&mut page.app, Named::Enter);
    wait(&mut live, &mut page.app);
    assert!(!page.form_open());
    live.tab_to(&mut page.app, &stop_id("vault-disconnect", vault.display()));
    live.named(&mut page.app, Named::Enter);
    // Enter by odpojení zrušil, potvrdí ho až tlačítko.
    live.send(&mut page.app, Message::PromptSubmit);
    wait(&mut live, &mut page.app);
    assert!(shows(&page.app, "Připojit WebDAV…"));
    assert_eq!(focused(&mut live, &page.app), [Some(connect)]);
}

#[cfg(unix)]
#[test]
fn cancel_asks_about_a_changed_form_like_escape() {
    use super::vaults::VaultsMessage;
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    page.send(VaultsMessage::Connect(vault.clone()));
    click(&mut page.app, "Zrušit");
    assert!(!page.form_open() && page.app.prompt.is_none());
    page.send(VaultsMessage::Connect(vault));
    page.fill(DAV, "tajne-heslo");
    page.send(VaultsMessage::Cancel);
    assert!(page.form_open() && shows(&page.app, "Připojení není uložené"));
    click(&mut page.app, "Zpět k úpravám");
    assert!(page.form_open());
    page.send(VaultsMessage::Cancel);
    click(&mut page.app, "Zahodit");
    assert!(!page.form_open());
}

#[test]
fn a_click_beside_an_open_list_only_closes_it() {
    let (_dir, mut app) = settings_in("files");
    let mut live = Live::new();
    let label = live.visible(&app, "Nové poznámky").expect("volba");
    let picker = Point::new(controls_right() - 12.0, label.y + 20.0);
    let beside = live.visible(&app, "Editor").expect("oddíl").center();
    live.click(&mut app, picker);
    let messages = live.click(&mut app, beside);
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Settings(SettingsMessage::Menu(false))]
        ),
        "{messages:?}"
    );
    let section = |app: &Samar| app.settings.as_ref().unwrap().section;
    assert_eq!(section(&app), "files");
    live.click(&mut app, beside);
    assert_eq!(section(&app), "editor");
}

#[test]
fn the_navigation_is_one_stop_with_home_and_end() {
    use super::focus_ring::stop_id;
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    live.tab_to(&mut app, &stop_id("nav", "editor"));
    let section = |app: &Samar| app.settings.as_ref().unwrap().section;
    for (key, expected) in [
        (Named::End, "about"),
        (Named::Home, "general"),
        (Named::ArrowDown, "appearance"),
        (Named::ArrowUp, "general"),
        (Named::Enter, "general"),
    ] {
        live.named(&mut app, key);
        assert_eq!(section(&app), expected, "{key:?}");
        assert_eq!(
            focused(&mut live, &app),
            [Some(stop_id("nav", expected))],
            "{key:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn enter_in_the_search_moves_the_focus_to_the_result() {
    use super::focus_ring::stop_id;
    use super::settings::{field_id, search_id};
    use iced::advanced::widget::operation::focusable::focus;
    let mut page = Vaults::new("");
    let mut live = Live::new();
    for (query, expected) in [
        ("editor.wrap", field_id("editor.wrap")),
        ("vaulty", stop_id("vaults", "pick")),
    ] {
        page.setting(SettingsMessage::Search(query.into()));
        live.operate(&page.app, focus::<()>(search_id()));
        live.named(&mut page.app, Named::Enter);
        assert!(page.app.settings.as_ref().unwrap().search.is_empty());
        assert_eq!(focused(&mut live, &page.app), [Some(expected)], "{query}");
    }
}

#[test]
fn an_invalid_value_explains_why_settings_do_not_close() {
    use super::settings::field_id;
    use super::settings_view::LEAVE_BLOCKED;
    const KEY: &str = "editor.autosave-delay";
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    let app = &mut app;
    live.tab_to(app, &field_id(KEY));
    let draft = |text: &str| Message::Settings(SettingsMessage::Draft(KEY, text.to_owned()));
    live.send(app, draft("abc"));
    live.named(app, Named::Escape);
    assert!(app.settings.is_some());
    assert_eq!(focused(&mut live, app), [Some(field_id(KEY))]);
    assert!(shows(app, LEAVE_BLOCKED));
    assert_eq!(app.settings.as_ref().unwrap().focus, Some(KEY));
    live.send(app, draft("2"));
    live.send(app, Message::Settings(SettingsMessage::Commit(KEY)));
    assert!(!shows(app, LEAVE_BLOCKED));
    assert_eq!(app.settings.as_ref().unwrap().focus, None);
    live.named(app, Named::Escape);
    assert!(app.settings.is_none());
}

#[test]
fn the_focus_frame_waits_for_a_key_after_a_click() {
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    let quiet = |app: &Samar| app.settings.as_ref().unwrap().ring.quiet;
    assert!(!quiet(&app));
    let at = live.visible(&app, "Vzhled").expect("oddíl").center();
    live.click(&mut app, at);
    let vzhled = super::focus_ring::stop_id("nav", "appearance");
    assert_eq!(focused(&mut live, &app), [Some(vzhled)]);
    assert!(quiet(&app), "po kliku bez rámečku");
    live.named(&mut app, Named::ArrowDown);
    assert!(!quiet(&app), "klávesa rámeček ukáže");
}

#[test]
fn the_unit_is_in_the_field_until_it_is_edited() {
    use super::settings::field_id;
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    assert!(live.visible(&app, "1 s").is_some());
    live.tab_to(&mut app, &field_id("editor.autosave-delay"));
    assert!(live.visible(&app, "1 s").is_none());
    assert_eq!(field_text(&app, "editor.autosave-delay"), "1");
    // Pole s jednotkou i bez ní jsou stejně široká a pod sebou.
    let place = |live: &mut Live, key| bounds_of(live, &app, field_id(key)).expect("pole");
    let delay = place(&mut live, "editor.autosave-delay");
    let indent = place(&mut live, "editor.indent");
    assert_eq!((delay.x, delay.width), (indent.x, indent.width));
}

#[test]
fn a_changed_option_does_not_move_its_control() {
    use super::settings::field_id;
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    let wrap = field_id("editor.wrap");
    let before = bounds_of(&mut live, &app, wrap.clone()).expect("přepínač");
    live.tab_to(&mut app, &wrap);
    live.named(&mut app, Named::Space);
    assert!(shows(&app, "Nastaveno pro tento vault"));
    assert_eq!(bounds_of(&mut live, &app, wrap), Some(before));
}

#[test]
fn the_module_count_fits_with_a_large_font() {
    let (_dir, mut app) = settings_in("general");
    let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
        id: super::modules::GRAPH,
        enable: false,
    }));
    for size in [13.0, 18.0, 24.0] {
        app.theme.font.size = size;
        let mut seen = 0;
        with_ui(&mut app, |ui| {
            let _ = ui.find(|candidate: Candidate<'_>| -> Option<Target> {
                if let Candidate::Text {
                    content,
                    bounds,
                    visible_bounds,
                    ..
                } = candidate
                    && content.split_once('/').is_some_and(|(on, all)| {
                        on.parse::<u8>().is_ok() && all.parse::<u8>().is_ok()
                    })
                {
                    let visible = visible_bounds.expect("počet je vidět");
                    assert!((visible.width - bounds.width).abs() < 0.1, "písmo {size}");
                    seen += 1;
                }
                None
            });
        });
        assert!(seen > 0, "písmo {size}");
    }
}

const SAVED: &str = "Uložené v klíčence. Ponech prázdné, pokud ho nechceš měnit.";

#[cfg(unix)]
#[test]
fn a_saved_token_is_told_and_deleted_only_on_request() {
    use super::focus_ring::stop_id;
    use super::settings::field_id;
    const DELETE: &str = "Smazat uložený token";
    let mut page = Vaults::new("[jira]\nurl = \"https://jira.example.com\"\n");
    let toggle = super::modules::ModuleToggle {
        id: super::modules::JIRA,
        enable: true,
    };
    let _ = page.app.update(Message::ToggleModule(toggle));
    let mut live = Live::new();
    let stored = || crate::secrets::lookup("jira.token").unwrap();
    // Klíčenka se ptá na pozadí, okno mezitím nestojí.
    page.hold(true);
    page.setting(SettingsMessage::Section(super::modules::JIRA));
    assert!(shows(&page.app, "Zjišťuji…") && !shows(&page.app, DELETE));
    page.hold(false);
    page.settle();
    assert!(shows(&page.app, "Není uložené.") && !shows(&page.app, DELETE));
    page.setting(SettingsMessage::Draft("jira.token", "tajny-token".into()));
    page.setting(SettingsMessage::Commit("jira.token"));
    page.settle();
    // Potvrzení je u pole, ne ve stavovém řádku pod oknem.
    assert!(shows(&page.app, SAVED));
    assert_eq!(page.app.message(), "");
    // Prázdné pole ukazuje zástupný text.
    assert_eq!(
        field_text(&page.app, "jira.token"),
        "uložené, ponech prázdné"
    );
    // Napsaný a smazaný znak: Enter ani odchod z pole token nesmaže.
    for leave in [
        SettingsMessage::Commit("jira.token"),
        SettingsMessage::Blur("jira.token"),
        SettingsMessage::Section("general"),
    ] {
        page.setting(SettingsMessage::Draft("jira.token", "x".into()));
        page.setting(SettingsMessage::Draft("jira.token", String::new()));
        page.setting(leave);
        page.settle();
        assert_eq!(stored().as_deref(), Some("tajny-token"));
        assert!(page.app.settings.as_ref().unwrap().drafts.is_empty());
    }
    // Mazání z klávesnice: Enter v dotazu ruší.
    page.setting(SettingsMessage::Section(super::modules::JIRA));
    let delete = stop_id("reset", "jira.token");
    live.tab_to(&mut page.app, &delete);
    live.named(&mut page.app, Named::Enter);
    assert!(shows(&page.app, "Smazat uložený token?") && shows(&page.app, "Zrušit (Enter)"));
    live.named(&mut page.app, Named::Enter);
    assert!(page.app.prompt.is_none());
    page.settle();
    assert_eq!(stored().as_deref(), Some("tajny-token"));
    assert_eq!(focused(&mut live, &page.app), [Some(delete)]);
    live.named(&mut page.app, Named::Enter);
    live.send(&mut page.app, Message::PromptSubmit);
    wait(&mut live, &mut page.app);
    assert_eq!(stored(), None);
    assert!(shows(&page.app, "Není uložené.") && !shows(&page.app, DELETE));
    assert_eq!(
        focused(&mut live, &page.app),
        [Some(field_id("jira.token"))]
    );
}

#[cfg(unix)]
#[test]
fn a_token_the_keyring_did_not_delete_is_told_at_the_field() {
    let mut page = Vaults::new("[jira]\ntoken = \"stary-token\"\n");
    let toggle = super::modules::ModuleToggle {
        id: super::modules::JIRA,
        enable: true,
    };
    let _ = page.app.update(Message::ToggleModule(toggle));
    let config =
        |page: &Vaults| fs::read_to_string(page.dir.path().join("config/config.toml")).unwrap();
    page.setting(SettingsMessage::Section(super::modules::JIRA));
    page.settle();
    // Čitelná hodnota ze souboru se neukazuje, jen se řekne, kde je.
    // Prázdné pole ukazuje zástupný text.
    assert_eq!(
        field_text(&page.app, "jira.token"),
        "uložené, ponech prázdné"
    );
    assert!(shows(
        &page.app,
        "Uložené čitelně v globálním config.toml. Ponech prázdné, pokud ho nechceš měnit."
    ));
    // Klíčenka neběží.
    let tool = page.dir.path().join("secret-tool");
    let works = fs::read_to_string(&tool).unwrap();
    fs::write(
        &tool,
        "#!/bin/sh\necho 'Cannot autolaunch D-Bus without X11' >&2\nexit 1\n",
    )
    .unwrap();
    click(&mut page.app, "Smazat uložený token");
    click(&mut page.app, "Smazat");
    page.settle();
    assert!(!config(&page).contains("stary-token"));
    assert!(shows(
        &page.app,
        "Ze souboru je hodnota smazaná. V klíčence ale mohla zůstat: systémová klíčenka neběží."
    ));
    assert!(shows(
        &page.app,
        "Nejde zjistit, systémová klíčenka neběží."
    ));
    // Klíčenka zase běží a token v ní je.
    fs::write(&tool, works).unwrap();
    crate::secrets::store("jira.token", "token", "tajny-token").unwrap();
    click(&mut page.app, "Zjistit znovu");
    page.settle();
    assert!(shows(&page.app, SAVED));
    // Zamčená: řekne to, a po odemčení je stav znovu vidět.
    lock(&page, false);
    click(&mut page.app, "Smazat uložený token");
    click(&mut page.app, "Smazat");
    page.settle();
    assert!(shows(
        &page.app,
        "Hodnota v klíčence zůstala, protože klíčenka je zamčená. Odemkni ji a zkus to znovu."
    ));
    lock(&page, true);
    click(&mut page.app, "Odemknout klíčenku");
    page.settle();
    assert!(shows(&page.app, SAVED));
}

#[test]
fn copying_a_path_is_confirmed_by_its_link() {
    use super::settings::COPIED_FOR;
    let (_dir, mut app) = settings_in("about");
    click(&mut app, "Kopírovat cestu");
    assert!(shows(&app, "Zkopírováno"));
    assert_eq!(app.message(), "", "stavový řádek pod oknem není vidět");
    let later = Instant::now() + COPIED_FOR;
    let _ = app.update(Message::Tick(later));
    assert!(!shows(&app, "Zkopírováno") && shows(&app, "Kopírovat cestu"));
    // Mimo Nastavení to řekne stavový řádek.
    app.close_settings();
    let _ = app.update(Message::CopyPath("/projekty/a.md".into()));
    assert_eq!(app.message(), "Cesta zkopírována: /projekty/a.md");
}

#[test]
fn messages_are_shown_inside_the_settings_dialog() {
    use super::focus_ring::stop_id;
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    app.notice = Some("Něco se nepovedlo.".into());
    app.inform("Něco se povedlo.");
    // Hlavní okno pod dialogem ukazuje totéž, řádek dialogu má vlastní křížek.
    let close = stop_id("notice", "close");
    assert!(bounds_of(&mut live, &app, close.clone()).is_some());
    live.tab_to(&mut app, &close);
    live.named(&mut app, Named::Enter);
    assert!(app.notice.is_none() && !shows(&app, "Něco se nepovedlo."));
    assert!(bounds_of(&mut live, &app, close).is_none());
    assert_eq!(focused(&mut live, &app).len(), 1, "fokus se neztratí");
}

#[test]
fn a_broken_theme_file_is_one_czech_sentence_shown_once() {
    use samar_core::settings::Value;
    const SENTENCE: &str = "Motiv se nepodařilo načíst: chyba v theme.toml na řádku 1.";
    let count = |app: &Samar| {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(0));
        let counter = std::sync::Arc::clone(&seen);
        let window = app.settings.as_ref().expect("otevřené Nastavení");
        let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.settings_view(window));
        let _ = ui.find(move |candidate: Candidate<'_>| -> Option<Target> {
            if let Candidate::Text { content, .. } = candidate {
                assert!(!content.contains("TOML parse error"), "{content}");
                if content == SENTENCE {
                    *counter.lock().unwrap() += 1;
                }
            }
            None
        });
        let count: usize = *seen.lock().unwrap();
        count
    };
    let (dir, mut app) = settings_in("appearance");
    let file = dir.path().join(".samar/theme.toml");
    let reload = |app: &mut Samar| {
        let theme = samar_theme::Theme::load_or_default(&file).map_err(|e| e.to_string());
        let _ = app.update(Message::ThemeReloaded(theme));
    };
    fs::write(&file, "[colors\n").unwrap();
    reload(&mut app);
    assert_eq!(count(&app), 1, "ve stavovém řádku dialogu");
    // Změna motivu rozbitý soubor nepřepíše: chyba je u volby a dole se neopakuje.
    let set = SettingsMessage::Set("theme.preset", Value::Text("dark".into()));
    let _ = app.update(Message::Settings(set));
    let window = app.settings.as_ref().unwrap();
    assert!(window.errors["theme.preset"].starts_with(SENTENCE));
    assert_eq!(count(&app), 1, "jen u volby");
    assert_eq!(fs::read_to_string(&file).unwrap(), "[colors\n");
    // Oprava souboru chybu odebere i u volby.
    fs::write(&file, "").unwrap();
    reload(&mut app);
    assert_eq!(count(&app), 0);
    assert!(app.settings.as_ref().unwrap().errors.is_empty());
}

/// Napíše text klávesu po klávese do pole s fokusem.
fn type_text(live: &mut Live, app: &mut Samar, text: &str) {
    for letter in text.chars() {
        let key = iced::keyboard::Key::Character(letter.to_string().into());
        live.key(app, key, Modifiers::empty());
    }
}

#[test]
fn a_property_is_saved_when_its_field_is_left_and_escape_takes_it_back() {
    use super::bars::PanelTab;
    use super::meta::property_id;
    let (_dir, mut app) = open_vault_and_note(
        &[
            ("a.md", "---\nstav: x\ntermin: 2026-01-02\n---\ntext\n"),
            ("b.md", "B"),
        ],
        "a",
    );
    let app = &mut app;
    let _ = app.update(Message::PanelTab(PanelTab::Properties));
    let mut live = Live::new();
    let stav = bounds_of(&mut live, app, property_id("stav")).expect("pole stav");
    let termin = bounds_of(&mut live, app, property_id("termin")).expect("pole termin");
    // Každý klik jinam za konec textu: dva rychlé na totéž místo by byly dvojklik (výběr slova).
    let mut from_right = 0.0;
    let mut end = |field: iced::Rectangle| {
        from_right += 10.0;
        Point::new(field.x + field.width - from_right, field.center_y())
    };
    let value = |app: &Samar, line: &str| app.editor.editor().text().lines().any(|l| l == line);

    // Klik do jiného pole hodnotu uloží.
    live.click(app, end(stav));
    type_text(&mut live, app, "yz");
    assert!(value(app, "stav: x"), "během psaní se nezapisuje");
    live.click(app, end(termin));
    assert!(value(app, "stav: xyz"), "{}", app.editor.editor().text());

    // Escape vrátí původní hodnotu a nic nezapíše.
    live.click(app, end(stav));
    type_text(&mut live, app, "!");
    live.named(app, Named::Escape);
    live.click(app, end(termin));
    assert!(value(app, "stav: xyz"), "{}", app.editor.editor().text());

    // Neplatné datum se nezapíše, rozepsaný text zůstane i s chybou.
    type_text(&mut live, app, "9");
    live.click(app, end(stav));
    assert!(value(app, "termin: 2026-01-02"));
    assert_eq!(app.property_draft("termin"), Some(("2026-01-029", true)));

    // Přepnutí poznámky uloží rozepsanou hodnotu do té, které patří.
    type_text(&mut live, app, "w");
    let _ = app.update(Message::OpenNote("b.md".into()));
    let _ = app.update(Message::OpenNote("a.md".into()));
    assert!(value(app, "stav: xyzw"), "{}", app.editor.editor().text());
}

#[test]
fn tab_walks_through_the_task_dialog_and_enter_saves_it() {
    use super::focus_ring::stop_id;
    use super::task_dialog::DialogMessage;
    use super::tasks::TaskCommand;
    let (_dir, mut app) = open_vault_and_note(&[("a.md", "")], "a");
    let app = &mut app;
    let mut live = Live::new();
    live.send(app, Message::TaskCommand(TaskCommand::Dialog));
    assert!(app.task_dialog.is_some());
    type_text(&mut live, app, "Koupit");
    let button = |message: DialogMessage| {
        iced::widget::Id::from(format!(
            "settings-prompt-{:?}",
            Message::TaskDialog(message)
        ))
    };
    // Stav je pod „Další údaje“, které jdou rozbalit z klávesnice.
    live.tab_to(app, &stop_id("form", "repeat"));
    live.tab_to(app, &button(DialogMessage::Details));
    live.named(app, Named::Enter);
    live.tab_to(app, &stop_id("form", "status"));
    live.tab_to(app, &button(DialogMessage::Save));
    // Shift+Tab se vrátí, Tab z posledního tlačítka začne zase polem popisu.
    let tab = || iced::keyboard::Key::Named(Named::Tab);
    live.key(app, tab(), Modifiers::SHIFT);
    assert_ne!(focused(&mut live, app), [Some(button(DialogMessage::Save))]);
    live.tab_to(app, &button(DialogMessage::Cancel));
    live.named(app, Named::Tab);
    type_text(&mut live, app, "!");
    // Esc zavře nejdřív rozbalený seznam, dialog zůstane.
    live.tab_to(app, &stop_id("form", "status"));
    live.named(app, Named::Enter);
    assert!(app.form_menu);
    live.named(app, Named::Escape);
    assert!(app.task_dialog.is_some() && !app.form_menu);
    live.tab_to(app, &button(DialogMessage::Save));
    live.named(app, Named::Enter);
    assert!(app.task_dialog.is_none());
    let text = app.editor.editor().text();
    assert!(text.contains("- [ ] Koupit!"), "{text}");

    // Escape dialog zavře bez zápisu.
    live.send(app, Message::TaskCommand(TaskCommand::Dialog));
    live.named(app, Named::Escape);
    assert!(app.task_dialog.is_none());
    assert_eq!(app.editor.editor().text(), text);
}

#[test]
fn tab_reaches_the_buttons_of_a_name_prompt_and_the_graph_filter() {
    let (dir, mut app) = open_vault_and_note(&[("a.md", "[[b]]"), ("b.md", "")], "a");
    let app = &mut app;
    let mut live = Live::new();
    let new_note = Message::MenuPick(super::MenuItem::NewNote, String::new());
    live.send(app, new_note);
    type_text(&mut live, app, "Nova");
    let cancel = iced::widget::Id::from(format!("settings-prompt-{:?}", Message::PromptCancel));
    live.tab_to(app, &cancel);
    live.named(app, Named::Enter);
    assert!(app.prompt.is_none());
    assert!(
        !dir.path().join("Nova.md").exists(),
        "Enter na „Zrušit“ ruší"
    );

    let _ = app.update(Message::OpenGraphView);
    let mut seen = Vec::new();
    for _ in 0..12 {
        live.named(app, Named::Tab);
        seen.extend(focused(&mut live, app));
    }
    let global = super::focus_ring::stop_id("graph", "Globální");
    let orphans = super::focus_ring::stop_id("graph", "orphans");
    assert!(seen.contains(&Some(global)), "{seen:?}");
    assert!(seen.contains(&None), "pole filtru: {seen:?}");
    live.tab_to(app, &orphans);
    live.named(app, Named::Space);
    assert!(app.graph.filter.orphans);
}

/// Text otevřené poznámky.
fn note_text(app: &Samar) -> String {
    app.editor.editor().text()
}

#[test]
fn typing_after_a_click_in_the_tree_goes_to_the_note() {
    let trash = "[files]\ndelete-to = \"vault\"\n";
    let (dir, mut app) = open_vault_and_note(
        &[
            ("a.md", "slovo\n"),
            ("b.md", "B"),
            (".samar/config.toml", trash),
        ],
        "a",
    );
    let app = &mut app;
    let mut live = Live::new();
    let ctrl = |live: &mut Live, app: &mut Samar, letter: &str| {
        let key = iced::keyboard::Key::Character(letter.into());
        live.key(app, key, Modifiers::CTRL);
    };
    // Klik nechá klávesnici stromu; první znak se neztratí a další už píše editor sám.
    assert!(app.tree_has_focus() && app.editor.is_suspended());
    type_text(&mut live, app, "Ahoj");
    assert_eq!(note_text(app), "Ahojslovo\n");
    assert!(!app.tree_has_focus() && !app.editor.is_suspended());

    // Backspace, mezerník a zkratky textu také přejdou do editoru.
    click(app, "a");
    assert!(app.tree_has_focus());
    live.named(app, Named::Backspace);
    assert_eq!(note_text(app), "Ahoslovo\n");
    click(app, "a");
    live.named(app, Named::Space);
    assert_eq!(note_text(app), "Aho slovo\n");
    click(app, "a");
    ctrl(&mut live, app, "z");
    assert_ne!(note_text(app), "Aho slovo\n");
    assert!(!app.tree_has_focus());
    click(app, "a");
    let before = note_text(app);
    ctrl(&mut live, app, "b");
    assert!(note_text(app).contains("**"), "{}", note_text(app));
    assert_ne!(note_text(app), before);
    assert!(!app.tree_has_focus());

    // Šipky, PageDown a Delete dál patří stromu, text se nemění.
    click(app, "a");
    let before = note_text(app);
    live.named(app, Named::PageDown);
    assert_eq!(app.tree_cursor.as_deref(), Some("b.md"));
    live.named(app, Named::PageUp);
    assert_eq!(app.tree_cursor.as_deref(), Some("a.md"));
    live.named(app, Named::ArrowDown);
    live.named(app, Named::Delete);
    assert!(!dir.path().join("b.md").exists());
    assert!(app.prompt.is_none() && app.tree_has_focus());
    // Ctrl+Z hned po smazání vrátí soubor, ne úpravu textu.
    ctrl(&mut live, app, "z");
    assert!(dir.path().join("b.md").is_file() && app.tree_has_focus());
    assert_eq!(note_text(app), before);
}

#[test]
fn the_tree_does_not_type_into_a_note_opened_for_reading() {
    let (_dir, mut app) = open_vault_and_note(&[("a.md", "text")], "a");
    let app = &mut app;
    app.set_note_mode(samar_core::EditorMode::Reading);
    click(app, "a");
    let mut live = Live::new();
    type_text(&mut live, app, "x");
    live.named(app, Named::Backspace);
    assert_eq!(note_text(app), "text");
    assert!(app.tree_has_focus());
}

/// Poznámka s vlastnostmi v pravém panelu.
fn note_with_properties() -> (tempfile::TempDir, Samar) {
    let (dir, mut app) = open_vault_and_note(
        &[
            ("a.md", "---\nstav: x\ntermin: 2026-01-02\n---\n"),
            ("b.md", "B"),
        ],
        "a",
    );
    let _ = app.update(Message::PanelTab(super::bars::PanelTab::Properties));
    let _ = app.update(Message::Editor(Action::Resize(Size::new(600.0, 800.0))));
    (dir, app)
}

/// Klik na konec pole vlastnosti `key`, `from_right` bodů od pravého okraje: dva rychlé kliky na
/// totéž místo by byly dvojklik (výběr slova).
fn click_property(live: &mut Live, app: &mut Samar, key: &str, from_right: f32) {
    let field = bounds_of(live, app, super::meta::property_id(key)).expect("pole vlastnosti");
    let at = Point::new(field.x + field.width - from_right, field.center_y());
    live.click(app, at);
}

#[test]
fn the_keyboard_returns_to_the_note_after_a_property_and_the_switcher() {
    let (_dir, mut app) = note_with_properties();
    let app = &mut app;
    let mut live = Live::new();
    // Escape i Enter v poli vlastnosti vrátí klávesnici editoru.
    click_property(&mut live, app, "stav", 8.0);
    type_text(&mut live, app, "y");
    live.named(app, Named::Escape);
    let _ = app.update(Message::Editor(Action::GotoLine(4)));
    type_text(&mut live, app, "p");
    assert_eq!(note_text(app), "---\nstav: x\ntermin: 2026-01-02\n---\np");
    click_property(&mut live, app, "stav", 16.0);
    type_text(&mut live, app, "z");
    live.named(app, Named::Enter);
    assert!(focused(&mut live, app).is_empty(), "pole fokus pustilo");
    type_text(&mut live, app, "q");
    assert_eq!(note_text(app), "---\nstav: xz\ntermin: 2026-01-02\n---\npq");
    // Z pole vlastnosti přes přepínač rovnou do jiné poznámky.
    click_property(&mut live, app, "stav", 24.0);
    type_text(&mut live, app, "w");
    live.send(
        app,
        Message::OpenOverlay(super::palette::OverlayKind::Switcher),
    );
    type_text(&mut live, app, "b");
    live.named(app, Named::Enter);
    assert_eq!(open_note_path(app).as_deref(), Some("b.md"));
    type_text(&mut live, app, "c");
    assert_eq!(note_text(app), "cB");
}

#[test]
fn text_goes_to_the_half_of_the_window_that_was_activated() {
    let (_dir, mut app) = open_vault_and_note(&[("a.md", "A"), ("b.md", "B")], "a");
    let app = &mut app;
    let mut live = Live::new();
    live.send(app, Message::Split(crate::workspace::SplitDirection::Right));
    live.send(app, Message::OpenNote("b.md".into()));
    live.send(app, Message::FocusOtherGroup);
    assert_eq!(open_note_path(app).as_deref(), Some("a.md"));
    // Poznámka otevřená v druhé polovině: přepínač, zkratka i klik na tab ji aktivují a píše
    // se do ní.
    live.send(
        app,
        Message::OpenOverlay(super::palette::OverlayKind::Switcher),
    );
    type_text(&mut live, app, "b");
    live.named(app, Named::Enter);
    type_text(&mut live, app, "1");
    assert_eq!(open_note_path(app).as_deref(), Some("b.md"));
    assert_eq!(note_text(app), "1B");
    live.send(app, Message::FocusOtherGroup);
    type_text(&mut live, app, "2");
    assert_eq!(open_note_path(app).as_deref(), Some("a.md"));
    assert_eq!(note_text(app), "2A");
    live.send(app, Message::OtherTab(0));
    let active = open_note_path(app);
    let before = note_text(app);
    type_text(&mut live, app, "3");
    assert_eq!(open_note_path(app), active, "psaní polovinu nepřepne");
    assert_eq!(note_text(app).len(), before.len() + 1);
    // Zavření poloviny vrátí klávesnici té, která zbyla.
    live.send(app, Message::CloseGroup);
    let before = note_text(app);
    type_text(&mut live, app, "4");
    assert_eq!(note_text(app).len(), before.len() + 1);
}

#[test]
fn tab_saves_a_property_and_walks_around_the_panel() {
    use super::meta::property_id;
    let (_dir, mut app) = note_with_properties();
    let app = &mut app;
    let mut live = Live::new();
    click_property(&mut live, app, "stav", 32.0);
    type_text(&mut live, app, "y");
    let kind = |key| Some(super::focus_ring::stop_id("kind", key));
    live.named(app, Named::Tab);
    assert!(note_text(app).contains("stav: xy\n"), "{}", note_text(app));
    assert_eq!(focused(&mut live, app), [kind("stav")]);
    live.named(app, Named::Tab);
    assert_eq!(focused(&mut live, app), [Some(property_id("termin"))]);
    let back = |live: &mut Live, app: &mut Samar| {
        live.key(
            app,
            iced::keyboard::Key::Named(Named::Tab),
            Modifiers::SHIFT,
        );
    };
    back(&mut live, app);
    assert_eq!(focused(&mut live, app), [kind("stav")]);
    back(&mut live, app);
    assert_eq!(focused(&mut live, app), [Some(property_id("stav"))]);
    // Zpět z první vlastnosti na konec kruhu (pole nové vlastnosti) a Tab zase na začátek.
    back(&mut live, app);
    assert_eq!(focused(&mut live, app), [None]);
    live.named(app, Named::Tab);
    assert_eq!(focused(&mut live, app), [Some(property_id("stav"))]);
    type_text(&mut live, app, "!");
    live.named(app, Named::Escape);
    assert!(focused(&mut live, app).is_empty());
    assert!(!app.editor.is_suspended());
    assert!(note_text(app).contains("stav: xy\n"));
}

#[test]
fn an_invalid_property_survives_closing_the_window() {
    let (dir, mut first) = note_with_properties();
    let state = tempfile::tempdir().unwrap();
    let file = state.path().join("ui-state.toml");
    first.ui_state_path = Some(file.clone());
    let mut live = Live::new();
    click_property(&mut live, &mut first, "termin", 40.0);
    type_text(&mut live, &mut first, "9");
    let _ = first.update(Message::CloseRequested);
    assert!(first.prompt.is_none(), "zavření se nezdrží");
    drop(first);
    let reopened = || {
        let mut app = app();
        app.ui_state_path = Some(file.clone());
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let _ = app.update(Message::PanelTab(super::bars::PanelTab::Properties));
        app
    };
    let mut second = reopened();
    assert_eq!(second.property_draft("termin"), Some(("2026-01-029", true)));
    assert!(shows(&second, "Není datum ve tvaru RRRR-MM-DD, neuloženo."));
    // Do vaultu se nic nezapsalo; zahozená hodnota se už nevrátí.
    let on_disk = fs::read_to_string(dir.path().join("a.md")).unwrap();
    assert!(on_disk.contains("termin: 2026-01-02\n"));
    let mut live = Live::new();
    click_property(&mut live, &mut second, "termin", 48.0);
    live.named(&mut second, Named::Escape);
    assert_eq!(reopened().property_draft("termin"), None);
}

#[test]
fn the_enter_hint_follows_the_focus_in_a_question() {
    let dir = vault_dir(&[("a.md", "A")]);
    let global = tempfile::tempdir().unwrap();
    let file = global.path().join("config.toml");
    fs::write(&file, "[files]\ndelete-to = \"direct\"\n").unwrap();
    let mut app = app();
    app.global_config = Some(file);
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let app = &mut app;
    let mut live = Live::new();
    live.send(app, Message::ContextMenu("a.md".into()));
    live.send(
        app,
        Message::MenuPick(super::MenuItem::Trash, "a.md".into()),
    );
    assert!(shows(app, "Zrušit (Enter)") && shows(app, "Smazat natrvalo"));
    let id = super::focus_ring::prompt_stop_id;
    live.tab_to(app, &id(&Message::PromptSubmit));
    assert!(shows(app, "Zrušit") && shows(app, "Smazat natrvalo (Enter)"));
    live.tab_to(app, &id(&Message::PromptCancel));
    assert!(shows(app, "Zrušit (Enter)") && shows(app, "Smazat natrvalo"));
    live.named(app, Named::Enter);
    assert!(app.prompt.is_none() && dir.path().join("a.md").exists());
    // Další dotaz začíná znovu od výchozího tlačítka.
    live.send(app, Message::NewEntry(true));
    assert!(shows(app, "Vytvořit (Enter)") && shows(app, "Zrušit"));
}

#[test]
fn selected_text_in_fields_is_readable_in_every_theme() {
    use iced::widget::text_input::Status;
    for (name, _) in samar_theme::PRESETS {
        let theme = samar_theme::Theme::from_toml(&format!("preset = \"{name}\"\n")).unwrap();
        for look in [
            crate::style::field(&theme, Status::Focused { is_hovered: false }),
            crate::style::invalid_field(&theme, Status::Focused { is_hovered: false }),
        ] {
            let rgba = |c: iced::Color| {
                let [r, g, b, a] = c.into_rgba8();
                samar_theme::Rgba::new(r, g, b, a)
            };
            let ratio = samar_theme::contrast_ratio(rgba(look.value), rgba(look.selection));
            assert!(ratio >= 4.5, "{name}: {ratio:.2} : 1");
        }
    }
}

/// Pohled Úkoly s jedním opakovaným úkolem po termínu.
fn kanban_with_an_overdue_task() -> (tempfile::TempDir, Samar) {
    let line = "- [ ] Zalít kytky 🔁 every week 📅 2020-01-01\n";
    let (dir, mut app) = open_vault_and_note(&[("Domácnost.md", line)], "Domácnost");
    let task = samar_md::parse(line).tasks.remove(0);
    app.open_tasks_view();
    app.tasks.all = std::sync::Arc::new(vec![samar_index::IndexedTask {
        path: "Domácnost.md".to_owned(),
        line: task.line,
        depth: task.depth,
        parent: None,
        status: task.status,
        title: task.title.clone(),
        text: task.text.clone(),
        due: task.due.clone(),
        scheduled: None,
        start: None,
        created: None,
        done: None,
        cancelled: None,
        priority: None,
        recurrence: task.recurrence.clone(),
        id: None,
        depends_on: Vec::new(),
        heading: None,
    }]);
    let _ = app.update(Message::View(super::views::ViewMessage::Kind(
        super::views::ViewKind::Kanban,
    )));
    (dir, app)
}

#[test]
fn a_kanban_card_shows_every_detail_whole() {
    let (_dir, app) = kanban_with_an_overdue_task();
    let mut live = Live::new();
    let mut at = |label: &str| {
        live.visible(&app, label)
            .unwrap_or_else(|| panic!("{label:?} na kartě není"))
    };
    // Opakování je u termínu, samo by zabralo řádek.
    let due = at("📅 2020-01-01 🔁");
    let late = at("po termínu");
    // „Domácnost“ je i ve stromu a v tabech; na kartě je pod údaji.
    let one_line = due.height * 1.5;
    assert!(due.height < 30.0 && late.height < one_line);
    // Pod termínem hned následuje název poznámky, bez prázdného řádku.
    let details = due.y.max(late.y);
    let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
    let below = ui.find(move |candidate: Candidate<'_>| match &candidate {
        Candidate::Text {
            content, bounds, ..
        } if *content == "Domácnost"
            && bounds.y >= details + 1.0
            && bounds.y < details + 2.5 * due.height
            && bounds.x >= due.x - 1.0 =>
        {
            Some(Target::from(candidate))
        }
        _ => None,
    });
    assert!(below.is_ok(), "název poznámky má vlastní řádek");
}

#[test]
fn the_graph_legend_gives_each_colour_to_one_group() {
    let files: Vec<(String, String)> = (0..12)
        .flat_map(|tag| {
            // Tag s vyšším číslem je častější.
            (0..=tag).map(move |n| (format!("t{tag:02}-{n}.md"), format!("#tag{tag:02}\n")))
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let (_dir, mut app) = open_vault_and_note(&files, "t00-0");
    let pages = files
        .iter()
        .map(|(path, text)| samar_index::PageInfo {
            path: (*path).to_owned(),
            title: (*path).to_owned(),
            mtime_ns: 0,
            size: 1,
            tags: vec![text.trim().trim_start_matches('#').to_owned()],
            props: Vec::new(),
        })
        .collect();
    let _ = app.update(Message::OpenGraphView);
    app.graph.filter.orphans = true;
    app.graph.set_pages(pages);
    app.graph.set_links(Vec::new());
    let _ = app.update(Message::Graph(super::graph::GraphMessage::Legend(true)));
    assert!(shows(&app, "tag11") && shows(&app, "tag04"));
    assert!(shows(&app, "ostatní"));
    assert!(!shows(&app, "tag03") && !shows(&app, "tag00"));
}

#[test]
fn the_bookmark_command_is_named_by_what_it_will_do() {
    let (_dir, mut app) = open_vault_and_note(&[("a.md", "A")], "a");
    let palette = |app: &mut Samar| {
        let _ = app.update(Message::OpenOverlay(super::palette::OverlayKind::Palette));
        let _ = app.update(Message::OverlayInput("záložku".into()));
        let entries: Vec<String> = app
            .overlay
            .as_ref()
            .map_or_else(Vec::new, |overlay| overlay.labels());
        let _ = app.update(Message::OverlayClose);
        entries
    };
    let before = palette(&mut app);
    assert!(
        before.iter().any(|label| label == "Přidat záložku"),
        "{before:?}"
    );
    let _ = app.update(Message::ToggleCurrentBookmark);
    let after = palette(&mut app);
    assert!(
        after.iter().any(|label| label == "Odebrat záložku"),
        "{after:?}"
    );
    // Stránka Zkratky stav nezná a říká obojí.
    assert_eq!(
        super::palette::Command::ToggleBookmark.label(),
        "Přidat nebo odebrat záložku"
    );
}

/// Otevřené Nastavení na oddílu Editor se dvěma pravidly režimu.
fn rules_page() -> (tempfile::TempDir, Samar) {
    let config = "[[editor.rule]]\nfolder = \"A\"\nmode = \"reading\"\nmoje = 1\n\n[[editor.rule]]\nfolder = \"B\"\nmode = \"source\"\n";
    let dir = vault_dir(&[("A/a.md", "x"), (".samar/config.toml", config)]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenSettings);
    let _ = app.update(Message::Settings(SettingsMessage::Section("editor")));
    (dir, app)
}

fn config_of(dir: &tempfile::TempDir) -> String {
    fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap()
}

/// Odroluje Nastavení na seznam pravidel.
fn show_rules(live: &mut Live, app: &mut Samar) {
    let goto = Message::Settings(SettingsMessage::Goto("editor.rule"));
    live.send(app, goto);
}

fn click_seen(live: &mut Live, app: &mut Samar, label: &str) {
    let place = live.visible(app, label);
    let place = place.unwrap_or_else(|| panic!("{label:?} není vidět"));
    live.click(app, place.center());
}

#[test]
fn a_list_item_is_opened_edited_removed_and_returned() {
    let (dir, mut app) = rules_page();
    let mut live = Live::new();
    show_rules(&mut live, &mut app);
    assert!(live.visible(&app, "upraveno ručně").is_some());
    click_seen(&mut live, &mut app, "Složka A → Čtení");
    assert!(live.visible(&app, "Vzor cesty").is_some());
    // „Zdroj“ má i výchozí režim výš na stránce, proto výběr šipkou v poli položky.
    let mode = item_field_id("editor.rule", "mode");
    live.tab_to(&mut app, &mode);
    live.named(&mut app, Named::ArrowLeft);
    let before = config_of(&dir);
    assert!(before.starts_with("[[editor.rule]]\nfolder = \"A\"\nmode = \"source\"\nmoje = 1\n"));
    // Tab k tlačítku odroluje.
    live.tab_to(&mut app, &super::focus_ring::stop_id("done", "editor.rule"));
    click_seen(&mut live, &mut app, "Hotovo");
    assert!(live.visible(&app, "Vzor cesty").is_none());
    show_rules(&mut live, &mut app);
    click_seen(&mut live, &mut app, "Odebrat");
    assert!(!config_of(&dir).contains("\"A\""));
    assert!(live.visible(&app, "Složka A → Zdroj").is_none());
    // „Zpět“ má i hláška v okně pod Nastavením, kliknout jde jen na tu v něm.
    let undo = super::focus_ring::stop_id("notice", "undo");
    let place = bounds_of(&mut live, &app, undo).expect("Zpět");
    live.click(&mut app, place.center());
    assert_eq!(config_of(&dir), before);
    click_seen(&mut live, &mut app, "Pokročilé: upravit jako TOML");
    live.tab_to(&mut app, &super::focus_ring::stop_id("save", "editor.rule"));
}

#[test]
fn a_list_is_operated_without_a_mouse() {
    use super::list_form::row_id;
    let (dir, mut app) = rules_page();
    let mut live = Live::new();
    show_rules(&mut live, &mut app);
    let key = "editor.rule";
    live.tab_to(&mut app, &row_id(key, 0));
    // Alt+šipky posunou položku a fokus jde s ní; na kraji se nic nestane, ani s oddílem.
    let alt = |live: &mut Live, app: &mut Samar, arrow: Named| {
        live.key(app, iced::keyboard::Key::Named(arrow), Modifiers::ALT);
    };
    alt(&mut live, &mut app, Named::ArrowUp);
    alt(&mut live, &mut app, Named::ArrowDown);
    assert!(config_of(&dir).starts_with("[[editor.rule]]\nfolder = \"B\""));
    assert_eq!(focused(&mut live, &app), [Some(row_id(key, 1))]);
    alt(&mut live, &mut app, Named::ArrowDown);
    alt(&mut live, &mut app, Named::ArrowUp);
    assert!(config_of(&dir).starts_with("[[editor.rule]]\nfolder = \"A\""));
    assert_eq!(focused(&mut live, &app), [Some(row_id(key, 0))]);
    assert_eq!(app.settings.as_ref().unwrap().section, "editor");

    // Enter rozbalí, v poli se píše a Enter uloží.
    live.named(&mut app, Named::Enter);
    let pattern = item_field_id(key, "pattern");
    live.tab_to(&mut app, &pattern);
    live.key(
        &mut app,
        iced::keyboard::Key::Character("x".into()),
        Modifiers::empty(),
    );
    assert!(!config_of(&dir).contains("pattern"));
    live.named(&mut app, Named::Tab);
    assert!(config_of(&dir).contains("pattern = \"x\""));
    // Alt+šipka funguje i z pole a klávesnice v něm zůstane.
    live.tab_to(&mut app, &pattern);
    alt(&mut live, &mut app, Named::ArrowDown);
    assert!(config_of(&dir).starts_with("[[editor.rule]]\nfolder = \"B\""));
    assert_eq!(focused(&mut live, &app), [Some(pattern)]);

    // Nová položka začne ve svém prvním poli.
    live.tab_to(&mut app, &super::settings::field_id(key));
    live.named(&mut app, Named::Enter);
    assert_eq!(
        focused(&mut live, &app),
        [Some(item_field_id(key, "folder"))]
    );
    live.tab_to(&mut app, &super::focus_ring::stop_id("drop", key));
    live.named(&mut app, Named::Enter);
    assert_eq!(config_of(&dir).matches("[[editor.rule]]").count(), 2);
}

#[test]
fn resetting_a_list_asks_and_enter_cancels() {
    let (dir, mut app) = rules_page();
    let ask = |app: &mut Samar| {
        let reset = ListMessage::Reset;
        let _ = app.update(Message::Settings(SettingsMessage::List(
            "editor.rule",
            reset,
        )));
    };
    ask(&mut app);
    assert!(shows(
        &app,
        "Vrátit výchozí u seznamu „Režim editoru podle složky“?"
    ));
    click(&mut app, "Zrušit (Enter)");
    assert!(app.prompt.is_none() && config_of(&dir).contains("editor.rule"));
    ask(&mut app);
    // Stejný text má i odkaz pod dotazem, kliknutí podle textu by trefilo jeho.
    let _ = app.update(Message::PromptSubmit);
    assert!(!config_of(&dir).contains("editor.rule"));
}

#[test]
fn approving_an_extension_asks_and_is_operated_by_the_keyboard() {
    use super::focus_ring::{prompt_stop_id, stop_id};
    use super::settings::Scope;
    let dir = vault_dir(&[("a.md", "x")]);
    let folder = dir.path().join(".samar/extensions");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("slova.wasm");
    fs::write(&file, super::extensions::example()).unwrap();
    let global = dir.path().join("global.toml");
    let shared = "[extensions.slova]\nread = true\nnetwork = true\n";
    fs::write(&global, shared).unwrap();
    let mut app = app();
    app.global_config = Some(global.clone());
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenSettings);
    let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
        id: super::modules::EXTENSIONS,
        enable: true,
    }));
    let mut live = Live::new();
    let goto = Message::Settings(SettingsMessage::Goto("extensions"));
    live.send(&mut app, goto);
    let written = |global: &std::path::Path| fs::read_to_string(global).unwrap();
    let approve = stop_id("approve", "slova");
    live.tab_to(&mut app, &approve);
    live.named(&mut app, Named::Enter);
    assert!(shows(&app, "Schválit soubor rozšíření „slova“?"));
    for line in ["Začne platit:", "• Čtení poznámek", "• Přístup k síti"] {
        assert!(shows(&app, line), "{line}");
    }
    assert!(shows(&app, "Zobrazit celé otisky"));
    // Enter dotaz zruší a klávesnice se vrátí na odkaz.
    live.named(&mut app, Named::Enter);
    assert!(app.prompt.is_none() && !written(&global).contains("sha256"));
    assert_eq!(focused(&mut live, &app), [Some(approve)]);

    live.named(&mut app, Named::Enter);
    let full = Message::Settings(SettingsMessage::List("extensions", ListMessage::FullHash));
    live.tab_to(&mut app, &prompt_stop_id(&full));
    live.named(&mut app, Named::Enter);
    assert!(shows(&app, "Zkrátit otisky"));
    live.tab_to(&mut app, &prompt_stop_id(&Message::PromptSubmit));
    live.named(&mut app, Named::Enter);
    assert!(app.prompt.is_none());
    assert!(written(&global).contains("sha256 = "));
    assert!(shows(&app, "Soubor rozšíření slova je schválený."));

    // Sbalená karta řekne, že něco čeká, rozbalená to ukáže u položky a odmítnutí jen jednou.
    fs::write(&file, super::extensions::example_with("jiný")).unwrap();
    let _ = app.update(Message::FocusGained);
    let waits = "1 rozšíření čeká na schválení";
    assert!(!shows(&app, waits));
    let expand = Message::Settings(SettingsMessage::Expand(super::modules::EXTENSIONS));
    let _ = app.update(expand.clone());
    assert!(shows(&app, waits));
    let _ = app.update(expand);
    assert!(shows(&app, "Schválit novou verzi"));
    // Odkaz nese otisk, který stránka ukazovala; soubor je už jiný.
    let approve = ListMessage::Approve {
        name: "slova".to_owned(),
        hash: "0".repeat(64),
    };
    let _ = app.update(Message::Settings(SettingsMessage::List(
        "extensions",
        approve,
    )));
    assert!(app.prompt.is_none());
    let refused = "Soubor se mezitím změnil, zkontroluj ho a schval znovu.";
    let count = std::sync::Arc::new(std::sync::Mutex::new(0));
    let seen = std::sync::Arc::clone(&count);
    let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
    let _ = ui.find(move |candidate: Candidate<'_>| -> Option<Point> {
        if matches!(candidate, Candidate::Text { content, .. } if content == refused) {
            *seen.lock().unwrap() += 1;
        }
        None
    });
    assert_eq!(*count.lock().unwrap(), 1);
    drop(ui);

    // Poškozený soubor nejde schválit z hlavičky ani od pole Otisk a na schválení nečeká.
    fs::write(&file, "text").unwrap();
    let _ = app.update(Message::FocusGained);
    assert!(shows(&app, "slova – poškozený soubor, rozšíření neběží"));
    let toggle = Message::Settings(SettingsMessage::List("extensions", ListMessage::Toggle(0)));
    let _ = app.update(Message::Settings(SettingsMessage::Scope(Scope::Global)));
    let _ = app.update(toggle);
    assert!(shows(
        &app,
        "Soubor slova.wasm je poškozený nebo to není rozšíření."
    ));
    for label in ["Schválit novou verzi", "Schválit soubor"] {
        assert!(!shows(&app, label), "{label}");
    }
    let _ = app.update(Message::Settings(SettingsMessage::Expand(
        super::modules::EXTENSIONS,
    )));
    assert!(!shows(&app, waits));
    assert!(shows(&app, "1 soubor rozšíření nejde spustit"));
}

#[test]
fn the_vault_page_links_to_the_shared_extension() {
    use super::settings::Scope;
    let config = "[extensions.slova]\nwrite = true\n";
    let dir = vault_dir(&[("a.md", "x"), (".samar/config.toml", config)]);
    let global = dir.path().join("global.toml");
    fs::write(&global, "[extensions.slova]\nenabled = false\n").unwrap();
    let mut app = app();
    app.global_config = Some(global);
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenSettings);
    let mut live = Live::new();
    let goto = Message::Settings(SettingsMessage::Goto("extensions"));
    let toggle = Message::Settings(SettingsMessage::List("extensions", ListMessage::Toggle(0)));
    let note = "Oprávnění zapsaná ve vaultu se nepoužijí.";
    // Odkaz pod sbalenou hlavičkou i pod zamčeným přepínačem vede na stejné místo.
    for (id, open) in [
        (super::focus_ring::stop_id("shared", "extensions-0"), false),
        (super::focus_ring::stop_id("shared-on", "extensions"), true),
    ] {
        let _ = app.update(Message::Settings(SettingsMessage::Scope(Scope::Vault)));
        live.send(&mut app, goto.clone());
        assert!(shows(&app, note));
        if open {
            live.send(&mut app, toggle.clone());
            // Rozbalená položka mluví o oprávněních jednou, vlastním řádkem.
            assert!(!shows(&app, note));
            assert!(shows(&app, "Zapsáno ve vaultu, neplatí: změna poznámek"));
        }
        assert_eq!(count_texts(&app, "Otevřít ve společném nastavení"), 1);
        live.tab_to(&mut app, &id);
        live.named(&mut app, Named::Enter);
        assert_eq!(app.settings.as_ref().unwrap().scope, Scope::Global);
        assert!(shows(&app, "slova – vypnuté, po zapnutí: bez oprávnění"));
        assert!(shows(&app, "Změny se ukládají samy."));
        live.send(
            &mut app,
            Message::Settings(SettingsMessage::List("extensions", ListMessage::Done)),
        );
    }
}

/// Kolikrát je text `label` v rozhraní.
fn count_texts(app: &Samar, label: &'static str) -> usize {
    let count = std::sync::Arc::new(std::sync::Mutex::new(0));
    let seen = std::sync::Arc::clone(&count);
    let mut ui = Simulator::with_size(Settings::default(), WINDOW, app.view());
    let _ = ui.find(move |candidate: Candidate<'_>| -> Option<Point> {
        if matches!(candidate, Candidate::Text { content, .. } if content == label) {
            *seen.lock().unwrap() += 1;
        }
        None
    });
    *count.lock().unwrap()
}

#[test]
fn an_open_vault_item_shows_rights_in_one_line() {
    use super::focus_ring::stop_id;
    let config = "[extensions.slova]\nenabled = false\nread = true\nwrite = true\n";
    let dir = vault_dir(&[("a.md", "x"), (".samar/config.toml", config)]);
    let mut app = app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let _ = app.update(Message::OpenSettings);
    let mut live = Live::new();
    let goto = Message::Settings(SettingsMessage::Goto("extensions"));
    live.send(&mut app, goto);
    let toggle = ListMessage::Toggle(0);
    list_message(&mut app, &mut live, "extensions", toggle);
    let written = "Zapsáno ve vaultu, neplatí: čtení poznámek, změna poznámek";
    let link = "Otevřít ve společném nastavení";
    assert!(shows(&app, written));
    assert_eq!(count_texts(&app, link), 1);
    for label in [
        "Čtení poznámek",
        "Změna poznámek",
        "Přístup k síti",
        "Otisk souboru",
    ] {
        assert!(!shows(&app, label), "{label}");
    }
    live.tab_to(&mut app, &stop_id("drop-rights", "extensions"));
    live.named(&mut app, Named::Enter);
    assert_eq!(config_of(&dir), "[extensions.slova]\nenabled = false\n");
    assert!(shows(&app, "Oprávnění:"));
    assert!(!shows(&app, "Odebrat zapsaná oprávnění"));
    assert_eq!(count_texts(&app, link), 1);
}

#[test]
fn the_note_about_the_vault_list_is_not_indented() {
    let (_dir, mut app) = rules_page();
    let _ = app.update(Message::Settings(SettingsMessage::Scope(
        super::settings::Scope::Global,
    )));
    let mut live = Live::new();
    show_rules(&mut live, &mut app);
    let note = live.visible(&app, "Otevřený vault má vlastní seznam");
    let empty = live.visible(&app, "Režim editoru podle složky");
    assert_eq!(note.expect("poznámka").x, empty.expect("název").x);
}

/// Hláška má přednost před údaji, zkrátí se podle šířky okna a leží v prvku s bublinou.
#[test]
fn a_notice_fits_the_status_bar_at_common_widths() {
    let dir = vault_dir(&[("a.md", "pár slov\n")]);
    let folder = dir.path().join(".samar/extensions");
    fs::create_dir_all(&folder).unwrap();
    for name in ["a", "b", "c"] {
        fs::write(folder.join(format!("{name}.wasm")), "x").unwrap();
    }
    let mut app = app();
    // Otevření poznámky po startu hlášku nechá, pozdější klik na poznámku ji zavře.
    let _ = app.open_from_argument(&dir.path().join("a.md"));
    let whole = "3 rozšíření potřebují pozornost (Nastavení → Bloky a skripty)";
    assert_eq!(app.notice.as_deref(), Some(whole));
    // Začátek hlášky `start` ve stavovém řádku: text a jestli je celý v bublině.
    let shown = |app: &Samar, width: f32, start: &'static str| -> (String, bool) {
        let found = std::sync::Arc::new(std::sync::Mutex::new((Vec::new(), None)));
        let seen = std::sync::Arc::clone(&found);
        let bubble = iced::widget::Id::new(crate::bubble::BUBBLE_ID);
        let mut ui = Simulator::with_size(Settings::default(), Size::new(width, 800.0), app.view());
        let _ = ui.find(move |candidate: Candidate<'_>| -> Option<Point> {
            let mut seen = seen.lock().unwrap();
            match candidate {
                Candidate::Container {
                    id: Some(id),
                    bounds,
                    ..
                } if *id == bubble => seen.0.push(bounds),
                Candidate::Text {
                    content, bounds, ..
                } if content.starts_with(start) => seen.1 = Some((content.to_owned(), bounds)),
                _ => {}
            }
            None
        });
        let found = found.lock().unwrap();
        let (text, bounds) = found.1.clone().expect("hláška ve stavovém řádku");
        assert!(bounds.x + bounds.width <= width, "{text}");
        (text, found.0.contains(&bounds))
    };
    let start = "3 rozšíření potřebují pozornost";
    for width in [1100.0, 1280.0] {
        assert_eq!(shown(&app, width, start), (whole.to_owned(), true));
    }
    let single = "Rozšíření slova se změnilo, schval novou verzi (Nastavení → Bloky a skripty)";
    app.notice = Some(single.to_owned());
    let (text, tipped) = shown(&app, 1280.0, "Rozšíření slova");
    assert!(tipped && text == single, "{text}");
    // Dlouhá chyba se zkrátí v každém okně.
    app.notice = Some(format!("Chyba {}", "dlouhá ".repeat(60)));
    for width in [1100.0, 1280.0] {
        let (text, tipped) = shown(&app, width, "Chyba");
        assert!(tipped && text.ends_with('…'), "{text}");
    }
    assert!(!shows(&app, "uloženo"));
    app.notice = None;
    assert!(shows(&app, "uloženo"));
}

/// Zapne modul a otevře v Nastavení místo s volbou `key`.
fn module_option(module: &'static str, key: &'static str) -> (tempfile::TempDir, Samar, Live) {
    let (dir, mut app) = settings_in("general");
    let _ = app.update(Message::ToggleModule(super::modules::ModuleToggle {
        id: module,
        enable: true,
    }));
    let mut live = Live::new();
    live.send(&mut app, Message::Settings(SettingsMessage::Goto(key)));
    (dir, app, live)
}

fn list_message(app: &mut Samar, live: &mut Live, key: &'static str, message: ListMessage) {
    live.send(app, Message::Settings(SettingsMessage::List(key, message)));
}

fn search_of(app: &Samar) -> &str {
    &app.settings.as_ref().unwrap().search
}

fn error_at(app: &Samar, key: &str) -> Option<String> {
    app.settings.as_ref().unwrap().errors.get(key).cloned()
}

#[test]
fn tab_from_a_new_list_item_goes_to_its_next_field() {
    let key = "tasks.status";
    let (dir, mut app, mut live) = module_option(super::modules::TASKS, key);
    list_message(&mut app, &mut live, key, ListMessage::Add);
    assert_eq!(
        focused(&mut live, &app),
        [Some(item_field_id(key, "symbol"))]
    );
    type_text(&mut live, &mut app, "?");
    live.named(&mut app, Named::Tab);
    assert_eq!(focused(&mut live, &app), [Some(item_field_id(key, "name"))]);
    type_text(&mut live, &mut app, "Dotaz");
    live.named(&mut app, Named::Tab);
    assert!(config_of(&dir).contains("name = \"Dotaz\""));
    // Fokus je na dalším prvku formuláře a psaní nespadne do hledání.
    let at = focused(&mut live, &app);
    assert_eq!(at, [Some(item_field_id(key, "kind"))]);
    live.key(
        &mut app,
        iced::keyboard::Key::Named(Named::Tab),
        Modifiers::SHIFT,
    );
    assert_eq!(focused(&mut live, &app), [Some(item_field_id(key, "name"))]);
    assert_eq!(search_of(&app), "");
}

#[test]
fn typing_without_focus_does_not_reach_the_settings_search() {
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    assert!(focused(&mut live, &app).is_empty());
    type_text(&mut live, &mut app, "abc");
    assert_eq!(search_of(&app), "");
}

fn record(app: &mut Samar, action: &'static str, key: &str, modifiers: Modifiers) {
    let _ = app.update(Message::Settings(SettingsMessage::KeyRecord(action)));
    assert!(app.record_key(&iced::keyboard::Key::Character(key.into()), modifiers));
}

#[test]
fn editing_shortcuts_cannot_be_taken() {
    let (dir, mut app) = settings_in("general");
    record(&mut app, "find", "c", Modifiers::CTRL);
    let window = app.settings.as_ref().unwrap();
    assert_eq!(
        window.key_hint.as_deref(),
        Some("Ctrl+C kopíruje text a nejde přiřadit.")
    );
    assert_eq!(window.recording, Some("find"), "čeká na jinou zkratku");
    assert!(app.settings.as_ref().unwrap().key_clash.is_none());
    assert!(!dir.path().join(".samar/config.toml").exists() || !config_of(&dir).contains("find"));

    // Zápis přímo v souboru se nepoužije a varování to řekne.
    let dir = vault_dir(&[
        ("a.md", "x"),
        (".samar/config.toml", "[keys]\nfind = \"Ctrl+C\"\n"),
    ]);
    let mut app = super::tests::app();
    let _ = app.update(Message::OpenVault(dir.path().to_owned()));
    let running = app.keymap.shortcut("find").map(ToString::to_string);
    assert_eq!(running.as_deref(), Some("Ctrl+F"));
    let notice = format!("{:?}", app.notice);
    assert!(
        notice.contains("Ctrl+C kopíruje text a nejde přiřadit"),
        "{notice}"
    );
}

#[test]
fn recording_a_shortcut_advises_and_names_the_consequence() {
    let (_dir, mut app) = settings_in("keys");
    let mut live = Live::new();
    let filter = SettingsMessage::KeyFilter("Nová poznámka".to_owned());
    let _ = app.update(Message::Settings(filter));
    record(&mut app, "new-note", "g", Modifiers::empty());
    assert!(live.visible(&app, "G: Přidej Ctrl nebo Alt").is_some());
    assert_eq!(app.settings.as_ref().unwrap().recording, Some("new-note"));
    let f9 = iced::keyboard::Key::Named(Named::F9);
    assert!(app.record_key(&f9, Modifiers::empty()));
    assert_eq!(app.effective_shortcuts().0["new-note"], "F9");

    // Ctrl+N si mezitím vezme hledání; vrácení výchozí se zeptá stejně jako nahrání.
    record(&mut app, "find", "n", Modifiers::CTRL);
    let _ = app.update(Message::Settings(SettingsMessage::KeyReset("new-note")));
    let owner = app.action_label("find");
    let question = format!("Ctrl+N teď má {owner}; ta o ni přijde");
    assert!(live.visible(&app, &question).is_some(), "{question}");
    click_seen(&mut live, &mut app, "Přesunout sem");
    let shortcuts = app.effective_shortcuts().0;
    assert_eq!(
        (&*shortcuts["new-note"], &*shortcuts["find"]),
        ("Ctrl+N", "")
    );
}

#[test]
fn a_refused_shortcut_keeps_recording_and_runs_no_command() {
    use super::settings::field_id;
    let (_dir, mut app) = settings_in("keys");
    let app = &mut app;
    let mut live = Live::new();
    let recording = |app: &Samar| app.settings.as_ref().unwrap().recording;
    let filter = SettingsMessage::KeyFilter("Nová poznámka".to_owned());
    let _ = app.update(Message::Settings(filter));
    let field = bounds_of(&mut live, app, field_id("new-note")).expect("zkratka");
    let combo = |key: &str| iced::keyboard::Key::Character(key.into());
    live.click(app, field.center());
    assert_eq!(recording(app), Some("new-note"));
    // Samotný modifikátor čeká mlčky, písmeno a vyhrazená zkratka řeknou proč.
    live.key(
        app,
        iced::keyboard::Key::Named(Named::Control),
        Modifiers::CTRL,
    );
    assert!(app.settings.as_ref().unwrap().key_hint.is_none());
    type_text(&mut live, app, "g");
    assert!(live.visible(app, "G: Přidej Ctrl nebo Alt").is_some());
    live.key(app, combo("c"), Modifiers::CTRL);
    let reserved = "Ctrl+C kopíruje text a nejde přiřadit.";
    assert!(live.visible(app, reserved).is_some());
    live.named(app, Named::Tab);
    live.named(app, Named::Enter);
    assert_eq!(recording(app), Some("new-note"));
    // Ctrl+N po odmítnutí patří nahrávání (a je to dosavadní zkratka), ne nové poznámce.
    live.key(app, combo("n"), Modifiers::CTRL);
    assert!(app.prompt.is_none() && app.settings.is_some());
    assert_eq!(recording(app), None);
    assert_eq!(app.effective_shortcuts().0["new-note"], "Ctrl+N");

    // Esc nahrávání jen ukončí, klik mimo ovládací prvky taky.
    live.named(app, Named::Enter);
    assert_eq!(recording(app), Some("new-note"));
    live.key(app, combo("c"), Modifiers::CTRL);
    live.named(app, Named::Escape);
    assert!(app.settings.is_some() && recording(app).is_none());
    assert!(live.visible(app, reserved).is_none());
    live.named(app, Named::Enter);
    assert_eq!(recording(app), Some("new-note"));
    let name = live.visible(app, "Nová poznámka").expect("název");
    live.click(app, Point::new(name.x + 2.0, name.center_y()));
    assert_eq!(recording(app), None);
}

#[test]
fn a_held_shortcut_does_not_run_after_it_was_recorded() {
    use super::settings::field_id;
    let (_dir, mut app) = settings_in("keys");
    let app = &mut app;
    let mut live = Live::new();
    let filter = SettingsMessage::KeyFilter("Nová poznámka".to_owned());
    let _ = app.update(Message::Settings(filter));
    live.tab_to(app, &field_id("new-note"));
    live.named(app, Named::Enter);
    let combo = |key: &str| iced::keyboard::Key::Character(key.into());
    let control = || iced::keyboard::Key::Named(Named::Control);
    live.press(app, control(), Modifiers::empty(), false);
    live.press(app, combo("j"), Modifiers::CTRL, false);
    assert_eq!(app.settings.as_ref().unwrap().recording, None);
    assert_eq!(app.effective_shortcuts().0["new-note"], "Ctrl+J");
    for _ in 0..3 {
        live.press(app, combo("j"), Modifiers::CTRL, true);
    }
    assert!(app.prompt.is_none(), "podržená zkratka příkaz nespustí");
    // Ctrl je pořád dole, zkratka s jinou klávesou ale platí hned.
    live.key(app, comma(), Modifiers::CTRL);
    assert!(app.settings.is_none());
    live.press(app, combo("j"), Modifiers::CTRL, true);
    assert!(app.prompt.is_none());
    live.key(app, comma(), Modifiers::CTRL);
    assert!(app.settings.is_some());
    live.release(app, combo("j"), Modifiers::CTRL);
    live.release(app, control(), Modifiers::empty());
    live.tab_to(app, &field_id("new-note"));

    // Podržený Esc jen zruší nahrávání, Nastavení nezavře.
    let escape = iced::keyboard::Key::Named(Named::Escape);
    live.named(app, Named::Enter);
    assert_eq!(app.settings.as_ref().unwrap().recording, Some("new-note"));
    live.press(app, escape.clone(), Modifiers::empty(), false);
    live.press(app, escape.clone(), Modifiers::empty(), true);
    let window = app.settings.as_ref().expect("Nastavení");
    assert!(window.recording.is_none());
    live.release(app, escape, Modifiers::empty());

    // Zkratka Nastavení ho zavře a podržená ho znovu neotevře; po uvolnění ano.
    live.press(app, control(), Modifiers::empty(), false);
    live.press(app, comma(), Modifiers::CTRL, false);
    assert!(app.settings.is_none());
    live.press(app, comma(), Modifiers::CTRL, true);
    assert!(app.settings.is_none());
    live.release(app, comma(), Modifiers::CTRL);
    live.release(app, control(), Modifiers::empty());
    live.key(app, comma(), Modifiers::CTRL);
    assert!(app.settings.is_some());
}

#[test]
fn a_held_enter_answers_one_question_and_does_not_reach_the_note() {
    let (dir, mut app) = open_vault_and_note(&[("a.md", "A"), ("b.md", "[[a]]")], "a");
    let app = &mut app;
    let _ = app.update(Message::Editor(Action::Resize(Size::new(600.0, 800.0))));
    let mut live = Live::new();
    let enter = || iced::keyboard::Key::Named(Named::Enter);
    let hold = |live: &mut Live, app: &mut Samar| {
        live.press(app, enter(), Modifiers::empty(), false);
        live.press(app, enter(), Modifiers::empty(), true);
        live.press(app, enter(), Modifiers::empty(), true);
    };
    // Přejmenování se po Enteru ptá na odkazy; podržený Enter druhý dotaz nepotvrdí.
    live.send(app, Message::ContextMenu("a.md".into()));
    click(app, "Přejmenovat (F2)");
    live.send(app, Message::PromptInput("c".into()));
    hold(&mut live, app);
    assert!(app.prompt.is_some(), "druhý dotaz čeká");
    assert!(!dir.path().join("c.md").exists());
    live.release(app, enter(), Modifiers::empty());
    // Druhý stisk ho potvrdí a do poznámky nic nenapíše, další už ano.
    hold(&mut live, app);
    assert!(app.prompt.is_none());
    assert!(dir.path().join("c.md").is_file());
    live.send(app, Message::OpenNote("c.md".into()));
    live.press(app, enter(), Modifiers::empty(), true);
    assert_eq!(note_text(app), "A");
    live.release(app, enter(), Modifiers::empty());
    live.named(app, Named::Enter);
    assert_eq!(note_text(app), "\nA");
}

#[test]
fn a_letter_typed_before_enter_is_released_is_not_lost() {
    let (dir, mut app) = open_vault_and_note(&[("a.md", "A")], "a");
    let app = &mut app;
    let _ = app.update(Message::Editor(Action::Resize(Size::new(600.0, 800.0))));
    let mut live = Live::new();
    let enter = || iced::keyboard::Key::Named(Named::Enter);
    let letter = |text: &str| iced::keyboard::Key::Character(text.into());
    let none = Modifiers::empty();
    live.send(app, Message::NewEntry(true));
    live.send(app, Message::PromptInput("nova".into()));
    live.press(app, enter(), none, false);
    assert!(app.prompt.is_none());
    assert_eq!(open_note_path(app).as_deref(), Some("nova.md"));
    let before = note_text(app);
    live.press(app, enter(), none, true);
    assert_eq!(note_text(app), before, "podržený Enter neodřádkuje");
    live.press(app, letter("x"), none, false);
    live.press(app, letter("x"), none, true);
    live.press(app, enter(), none, true);
    live.release(app, enter(), none);
    live.release(app, letter("x"), none);
    assert_eq!(note_text(app).replacen("xx", "", 1), before);
    assert!(note_text(app).contains("xx"), "{}", note_text(app));
    assert!(dir.path().join("nova.md").is_file());
}

#[test]
fn a_held_enter_in_the_switcher_and_palette_stays_out_of_the_note() {
    use super::palette::OverlayKind;
    let enter = || iced::keyboard::Key::Named(Named::Enter);
    let none = Modifiers::empty();
    for (kind, query) in [
        (OverlayKind::Switcher, "b"),
        (OverlayKind::Palette, "zalozku"),
    ] {
        let (_dir, mut app) = open_vault_and_note(&[("a.md", "A"), ("b.md", "B")], "a");
        let app = &mut app;
        let _ = app.update(Message::Editor(Action::Resize(Size::new(600.0, 800.0))));
        let mut live = Live::new();
        live.send(app, Message::OpenOverlay(kind));
        type_text(&mut live, app, query);
        live.press(app, enter(), none, false);
        assert!(app.overlay.is_none(), "{kind:?}");
        let before = note_text(app);
        live.press(app, enter(), none, true);
        live.press(app, enter(), none, true);
        assert_eq!(note_text(app), before, "{kind:?}");
        // Písmeno projde i s Enterem dole, nový Enter po uvolnění taky.
        type_text(&mut live, app, "x");
        assert_eq!(note_text(app), format!("x{before}"), "{kind:?}");
        live.release(app, enter(), none);
        live.named(app, Named::Enter);
        assert_eq!(note_text(app), format!("x\n{before}"), "{kind:?}");
    }
}

#[test]
fn a_changed_colour_keeps_the_height_of_its_row() {
    use super::settings::field_id;
    for width in [900.0, 1100.0, 1280.0] {
        let (_dir, mut app) = settings_in("appearance");
        let mut live = Live::with_size(Size::new(width, 800.0));
        let colours: Vec<&'static str> = app
            .schema()
            .iter()
            .map(|setting| setting.key)
            .filter(|key| key.starts_with("theme.colors."))
            .collect();
        let mut compared = 0;
        for pair in colours.windows(2) {
            let next = field_id(pair[1]);
            let Some(before) = bounds_of(&mut live, &app, next.clone()) else {
                continue;
            };
            let value = samar_core::settings::Value::Text("#123456".to_owned());
            live.send(
                &mut app,
                Message::Settings(SettingsMessage::Set(pair[0], value)),
            );
            let after = bounds_of(&mut live, &app, next);
            assert_eq!(
                after.map(|b| b.y),
                Some(before.y),
                "{} při {width}",
                pair[0]
            );
            compared += 1;
        }
        assert!(compared > 0);
    }
}

#[test]
fn every_action_has_a_czech_name() {
    let app = app();
    for (id, _) in super::keys::DEFAULTS {
        assert_ne!(app.action_label(id), *id, "akce {id} nemá název");
    }
}

#[test]
fn long_paths_are_shortened_in_the_middle_and_stay_different() {
    let font = iced::Font::with_name("Fira Sans");
    let long = |end: &str| format!("Projekty/Velmi dlouhý název složky s poznámkami/{end}");
    let paths = [long("Leden"), long("Únor"), "Krátká".to_owned()];
    let shown = super::sidebar::ellipsize_rows(&paths, font, 14.0, 180.0);
    assert!(shown[0].starts_with("Proj") && shown[0].contains('…') && shown[0].ends_with("Leden"));
    assert!(shown[1].ends_with("Únor"));
    assert_ne!(shown[0], shown[1]);
    assert_eq!(shown[2], "Krátká");
}

#[test]
fn zero_reads_automatically_and_steps_to_the_smallest_value() {
    let (dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    let key = "editor.line-width";
    // Sousední volba, aby pole samo nemělo fokus.
    let goto = Message::Settings(SettingsMessage::Goto("editor.wrap"));
    live.send(&mut app, goto);
    assert!(live.visible(&app, "automaticky").is_some());
    assert!(live.visible(&app, "0 px").is_none());
    let step = |app: &mut Samar, delta| {
        let _ = app.update(Message::Settings(SettingsMessage::Step(key, delta)));
    };
    step(&mut app, 10);
    assert!(config_of(&dir).contains("line-width = 200"));
    step(&mut app, -10);
    assert!(!config_of(&dir).contains("line-width = 2"));
    // Psaní do pole s „automaticky“ začne od prázdného a pole drží klávesnici.
    let field = super::settings::field_id(key);
    live.tab_to(&mut app, &field);
    type_text(&mut live, &mut app, "50");
    assert_eq!(focused(&mut live, &app), [Some(field)]);
    live.named(&mut app, Named::Enter);
    let error = error_at(&app, key).unwrap_or_default();
    assert!(
        error.contains("od 200") && error.contains("automaticky"),
        "{error}"
    );
}

#[test]
fn two_task_statuses_cannot_share_a_symbol() {
    let key = "tasks.status";
    let (dir, mut app, mut live) = module_option(super::modules::TASKS, key);
    let add = |app: &mut Samar, live: &mut Live, symbol: &str, name: &str| {
        list_message(app, live, key, ListMessage::Add);
        type_text(live, app, symbol);
        live.named(app, Named::Tab);
        type_text(live, app, name);
        live.named(app, Named::Tab);
    };
    add(&mut app, &mut live, "?", "Otázka");
    list_message(&mut app, &mut live, key, ListMessage::Done);
    add(&mut app, &mut live, "?", "Jiná");
    assert!(live.visible(&app, "Znak ? už má stav Otázka.").is_some());
    assert_eq!(config_of(&dir).matches("[[tasks.status]]").count(), 1);
    // Vestavěný stav přebít jde, formulář to řekne.
    list_message(&mut app, &mut live, key, ListMessage::Discard);
    list_message(&mut app, &mut live, key, ListMessage::Toggle(0));
    let note = "Přebíjí vestavěný stav Otázka.";
    assert!(live.visible(&app, note).is_some());
}

#[test]
fn only_changed_options_say_where_they_come_from() {
    use super::settings_view::origin;
    assert_eq!(origin(false, false, false), None);
    let (_dir, mut app) = settings_in("editor");
    let mut live = Live::new();
    assert!(live.visible(&app, "Výchozí").is_none());
    // Řádek pod volbou po změně neposkočí.
    let key = "editor.wrap";
    live.send(&mut app, Message::Settings(SettingsMessage::Goto(key)));
    let next = |live: &mut Live, app: &Samar| {
        bounds_of(live, app, super::settings::field_id("editor.line-width")).map(|b| b.y)
    };
    let before = next(&mut live, &app);
    assert!(before.is_some());
    let off = SettingsMessage::Set(key, samar_core::settings::Value::Bool(false));
    let _ = app.update(Message::Settings(off));
    assert!(live.visible(&app, "Vrátit výchozí").is_some());
    assert_eq!(next(&mut live, &app), before);
}

#[test]
fn an_overridden_theme_offers_the_shared_one() {
    use samar_core::settings::Value;
    let (dir, mut app) = settings_in("appearance");
    app.global_config = Some(dir.path().join("spolecne/config.toml"));
    let _ = app.open_vault(dir.path());
    let mut live = Live::new();
    let scope = |scope| Message::Settings(SettingsMessage::Scope(scope));
    let set = |key, value: &str| {
        Message::Settings(SettingsMessage::Set(key, Value::Text(value.to_owned())))
    };
    live.send(&mut app, scope(super::settings::Scope::Global));
    live.send(&mut app, set("theme.preset", "ocean"));
    live.send(&mut app, scope(super::settings::Scope::Vault));
    live.send(&mut app, set("theme.preset", "dark"));
    assert!(live.visible(&app, "Použít společné").is_some());
    assert!(live.visible(&app, "Vrátit výchozí").is_none());
    let reset = SettingsMessage::Reset("theme.preset");
    live.send(&mut app, Message::Settings(reset));
    assert!(live.visible(&app, "Ze společného nastavení").is_some());
}

#[test]
fn a_new_item_starting_with_a_choice_is_framed_and_scrolled_into_view() {
    let (_dir, mut app) = rules_page();
    let mut live = Live::with_size(Size::new(900.0, 620.0));
    show_rules(&mut live, &mut app);
    list_message(&mut app, &mut live, "editor.rule", ListMessage::Add);
    let first = item_field_id("editor.rule", "folder");
    assert_eq!(focused(&mut live, &app), [Some(first)]);
    assert!(
        !app.settings.as_ref().unwrap().ring.quiet,
        "rámeček je vidět"
    );
    for label in ["Složka", "Vzor cesty", "Zahodit položku"] {
        assert!(live.visible(&app, label).is_some(), "{label} není vidět");
    }
}

#[test]
fn languages_have_names_and_the_menu_stays_open() {
    assert_eq!(super::spell::language_name("cs_CZ"), "Čeština");
    assert_eq!(super::spell::language_name("en_US"), "Angličtina");
    assert_eq!(super::spell::language_name("xx_YY"), "xx_YY");
    let key = "spellcheck.languages";
    assert!(super::pickers::stays_open(key));
    let (_dir, mut app, mut live) = module_option(super::modules::SPELLCHECK, key);
    app.settings.as_mut().unwrap().menu_open = true;
    let value = samar_core::settings::Value::Text("xx_YY".to_owned());
    let _ = app.update(Message::Settings(SettingsMessage::Set(key, value)));
    assert!(app.settings.as_ref().unwrap().menu_open);
    live.send(&mut app, Message::Settings(SettingsMessage::Goto(key)));
    assert!(live.visible(&app, "xx_YY (slovník chybí)").is_some());
}

#[test]
fn an_option_without_effect_is_skipped_by_tab_and_says_why() {
    let (_dir, mut app) = settings_in("general");
    let mut live = Live::new();
    let homepage = super::settings::field_id("homepage");
    live.send(
        &mut app,
        Message::Settings(SettingsMessage::Goto("homepage")),
    );
    let reason = samar_settings::depends_on("homepage").unwrap().reason;
    let startup = |app: &mut Samar, value: &str| {
        let value = samar_core::settings::Value::Text(value.to_owned());
        let _ = app.update(Message::Settings(SettingsMessage::Set("startup", value)));
    };
    startup(&mut app, "last");
    assert!(live.visible(&app, reason).is_some());
    assert!(bounds_of(&mut live, &app, homepage.clone()).is_none());
    startup(&mut app, "note");
    assert!(live.visible(&app, reason).is_none());
    assert!(bounds_of(&mut live, &app, homepage).is_some());
}

#[test]
fn a_property_checkbox_takes_tab_and_space() {
    use super::meta::property_id;
    let (_dir, mut app) =
        open_vault_and_note(&[("a.md", "---\nstav: x\nhotovo: false\n---\n")], "a");
    let app = &mut app;
    let _ = app.update(Message::PanelTab(super::bars::PanelTab::Properties));
    let mut live = Live::new();
    click_property(&mut live, app, "stav", 8.0);
    // Za hodnotou je výběr jejího typu.
    live.named(app, Named::Tab);
    live.named(app, Named::Tab);
    assert_eq!(focused(&mut live, app), [Some(property_id("hotovo"))]);
    live.named(app, Named::Space);
    assert!(
        note_text(app).contains("hotovo: true\n"),
        "{}",
        note_text(app)
    );
    // Tab jde dál, mezerník nic nenapsal do textu.
    live.named(app, Named::Tab);
    assert_ne!(focused(&mut live, app), [Some(property_id("hotovo"))]);
    assert!(note_text(app).ends_with("---\n"));
}

#[test]
fn escape_closes_the_menu_of_property_types() {
    let (_dir, mut app) = note_with_properties();
    let app = &mut app;
    let mut live = Live::new();
    let kind = super::focus_ring::stop_id("kind", "stav");
    let menu = bounds_of(&mut live, app, kind).expect("výběr typu");
    let closed = live.shot(app);
    live.click(app, menu.center());
    assert!(app.meta.menu);
    let shown = live.menu_bottom(app, menu, &closed);
    assert!(shown.is_some_and(|y| y > menu.y + 80.0), "{shown:?}");
    live.named(app, Named::Escape);
    assert!(!app.meta.menu);
    assert_eq!(live.menu_bottom(app, menu, &closed), None);
    assert!(note_text(app).contains("stav: x\n"));
}

#[test]
fn the_type_of_a_property_is_chosen_from_a_visible_menu() {
    use super::focus_ring::stop_id;
    use super::meta::property_id;
    let (_dir, mut app) = note_with_properties();
    let app = &mut app;
    let mut live = Live::new();
    // Tab: hodnota, její typ, další hodnota; zpět totéž.
    click_property(&mut live, app, "stav", 8.0);
    let kind = stop_id("kind", "stav");
    live.named(app, Named::Tab);
    assert_eq!(focused(&mut live, app), [Some(kind.clone())]);
    live.named(app, Named::Tab);
    assert_eq!(focused(&mut live, app), [Some(property_id("termin"))]);
    let shift_tab = iced::keyboard::Key::Named(Named::Tab);
    live.key(app, shift_tab, Modifiers::SHIFT);
    assert_eq!(focused(&mut live, app), [Some(kind.clone())]);

    // Šipka nahoru ani vlevo bez nabídky nic nemění, Enter i šipka dolů ji ukážou.
    let before = note_text(app);
    let select = bounds_of(&mut live, app, kind.clone()).expect("výběr typu");
    let closed = live.shot(app);
    live.named(app, Named::ArrowUp);
    live.named(app, Named::ArrowLeft);
    assert_eq!(live.menu_bottom(app, select, &closed), None);
    for key in [Named::Enter, Named::ArrowDown] {
        live.named(app, key);
        let shown = live.menu_bottom(app, select, &closed);
        assert!(shown.is_some_and(|y| y > select.y + 80.0), "{key:?}");
        live.named(app, Named::Escape);
        assert_eq!(live.menu_bottom(app, select, &closed), None);
    }
    assert_eq!(note_text(app), before);

    // Číslo z „x“ nejde: hodnota zůstane v poznámce i v poli a panel řekne proč.
    live.named(app, Named::Enter);
    live.named(app, Named::ArrowDown);
    live.named(app, Named::Enter);
    assert!(!app.meta.menu);
    assert_eq!(note_text(app), before);
    assert!(
        live.visible(app, "Není číslo, zůstává jako text.")
            .is_some()
    );
    click_property(&mut live, app, "stav", 16.0);
    live.named(app, Named::Backspace);
    type_text(&mut live, app, "5");
    live.named(app, Named::Enter);
    assert!(note_text(app).contains("stav: 5\n"), "{}", note_text(app));
    assert!(
        live.visible(app, "Není číslo, zůstává jako text.")
            .is_none()
    );

    // Výběr myší: klik na zaškrtávátko v nabídce hodnotu 5 taky nezahodí.
    let place = bounds_of(&mut live, app, kind).expect("výběr typu");
    let closed = live.shot(app);
    live.click(app, place.center());
    // Řádky nabídky jsou stejně vysoké jako výběr; zaškrtávátko je pátý, poslední.
    let last = place.y + place.height * 5.5;
    let bottom = live.menu_bottom(app, place, &closed).expect("nabídka");
    assert!(bottom > last, "{bottom}");
    live.click(app, Point::new(place.center_x(), last));
    assert!(!app.meta.menu);
    assert!(note_text(app).contains("stav: 5\n"), "{}", note_text(app));
    assert!(
        live.visible(app, "Není true ani false, zůstává jako text.")
            .is_some()
    );
}

#[test]
fn texts_point_to_forms_and_name_things_once() {
    for manifest in app().modules.manifests() {
        assert!(!manifest.description.contains("[["), "{}", manifest.id);
    }
    let key = "toolbar.item";
    let (_dir, mut app, mut live) = module_option(super::modules::NOTE_TOOLBAR, key);
    list_message(&mut app, &mut live, key, ListMessage::Add);
    assert!(live.visible(&app, "V celém vaultu").is_some());
    // Neexistující příkaz vybrat nejde, ani napsáním do hledání.
    live.tab_to(&mut app, &item_field_id(key, "action"));
    live.named(&mut app, Named::Enter);
    assert!(app.settings.as_ref().unwrap().menu_open);
    type_text(&mut live, &mut app, "xyzq");
    live.named(&mut app, Named::Enter);
    assert!(live.visible(&app, "xyzq").is_none());
    // Barva motivu, která je mezi tečkami, se vedle nich neopakuje.
    let [red, blue] = ["#ff0000", "#0000ff"].map(|c| c.parse::<samar_theme::Rgba>().unwrap());
    let extra = super::settings_view::extra_sample;
    assert_eq!(extra(&[red], Some(red)), None);
    assert_eq!(extra(&[red], Some(blue)), Some(blue));
    // Barvu motivu najdou oba názvy.
    for query in ["hlavní barva", "barva zvýraznění"] {
        let (_dir, mut app) = settings_in("general");
        let _ = app.update(Message::Settings(SettingsMessage::Search(query.to_owned())));
        assert!(shows(&app, "Hlavní barva"), "{query}");
    }
}

#[cfg(unix)]
#[test]
fn a_calendar_for_tasks_connects_and_disconnects_on_the_vault_card() {
    use super::vaults::{FormEdit, VaultsMessage};
    let mut page = Vaults::new("");
    let vault = page.vault("otevreny");
    // Každá část karty má svůj nadpis a pod ním svůj stav.
    assert!(shows(&page.app, "Synchronizace souborů (WebDAV)"));
    assert!(shows(&page.app, "Úkoly v kalendáři"));
    assert!(shows(&page.app, "Nastavení vaultu"));
    assert!(shows(&page.app, "Připojit kalendář…"));
    // Server při ukládání neodpovídá: připojení se uloží jako neověřené a plán se nepočítá.
    page.app.caldav_verify_with(|_, _| {
        samar_sync::caldav::client::Check::Unreachable(
            "Spojení s kalendářem se nezdařilo: timeout".to_owned(),
        )
    });
    page.send(VaultsMessage::ConnectCalendar(vault.clone()));
    assert!(shows(&page.app, "Adresa kalendáře") && shows(&page.app, "Najít kalendáře"));
    assert!(shows(&page.app, "Ověřit připojení"));
    assert!(!shows(&page.app, "Adresa WebDAV"));
    // Chyba je pod svým polem a nic se neuloží.
    page.send(VaultsMessage::Save);
    assert!(shows(
        &page.app,
        "Zadej adresu kalendáře, účtu nebo serveru."
    ));
    page.fill("https://server.example/cal/ukoly/", "tajne-heslo");
    page.send(VaultsMessage::Edit(FormEdit::Interval("15".into())));
    // Formulář WebDAV rozepsané údaje kalendáře nezahodí mlčky.
    page.send(VaultsMessage::Connect(vault.clone()));
    assert!(shows(&page.app, "Připojení není uložené"));
    click(&mut page.app, "Zpět k úpravám");
    assert!(shows(&page.app, "Adresa kalendáře") && !page.form_open());
    page.save();
    let window = page.app.settings.as_ref().unwrap();
    assert!(window.vaults.calendar.is_none(), "formulář se zavřel");
    let saved = page.connections();
    assert!(saved.contains("[[caldav]]") && saved.contains("interval = 15"));
    assert!(!saved.contains("tajne-heslo"), "heslo je v klíčence");
    assert!(shows(
        &page.app,
        "Uloženo, zatím neověřeno: server neodpovídá."
    ));
    assert!(
        !page.app.caldav_running(),
        "neověřené připojení plán nepočítá"
    );
    assert!(shows(&page.app, "Synchronizovat úkoly teď"));
    // Plán první synchronizace otevírá jen tohle tlačítko, žádný druhý odkaz vedle něj.
    assert!(!shows(&page.app, "Zobrazit dotaz…") && !shows(&page.app, "Potvrdit mazání…"));
    assert!(shows(&page.app, "Zatím nesynchronizováno."));
    assert!(shows(
        &page.app,
        "Automaticky začne až po první synchronizaci."
    ));
    // Po změně serveru heslo z klíčenky neplatí: pole ho nenabízí a formulář si o něj řekne.
    page.send(VaultsMessage::ConnectCalendar(vault.clone()));
    page.send(VaultsMessage::Edit(FormEdit::Url(
        "https://jiny.example/cal/ukoly/".into(),
    )));
    page.send(VaultsMessage::Save);
    assert!(shows(
        &page.app,
        "Server nebo uživatel se změnil, zadej heslo znovu."
    ));
    page.send(VaultsMessage::Edit(FormEdit::Url(
        "https://server.example/cal/ukoly/".into(),
    )));
    page.send(VaultsMessage::Cancel);
    assert!(
        page.app
            .settings
            .as_ref()
            .unwrap()
            .vaults
            .calendar
            .is_none()
    );
    // Odpojení se ptá; smaže připojení i heslo.
    page.send(VaultsMessage::DisconnectCalendar(vault));
    assert!(shows(&page.app, "Odpojit kalendář od vaultu „otevreny“?"));
    let _ = page.app.update(Message::PromptSubmit);
    page.settle();
    assert!(!page.connections().contains("[[caldav]]"));
    assert!(shows(&page.app, "Připojit kalendář…"));
    assert!(!shows(&page.app, "Synchronizovat úkoly teď"));
}

/// Dotaz synchronizace otevřený nad poznámkou si bere klávesnici: psaní ani Enter nesmí skončit
/// v textu a mazání Enter nikdy nepotvrdí.
#[test]
fn a_sync_question_over_the_note_takes_the_keyboard_and_enter_never_deletes() {
    use super::Prompt;
    use samar_sync::caldav::sync::{HeldDelete, Report};
    let (_dir, mut app) = open_vault_and_note(&[("Deník.md", "")], "Deník");
    let app = &mut app;
    let mut live = Live::new();
    live.click(app, Point::new(700.0, 120.0));
    type_text(&mut live, app, "ab");
    live.named(app, Named::Enter);
    // Kontrola: bez dotazu má klávesnici editor.
    assert_eq!(app.editor.editor().text(), "ab\n");

    // Úkoly: po automatickém běhu čeká mazání, dotaz otevře až kliknutí na stav.
    app.caldav_finished(Report {
        held_deletes: (1..=4)
            .map(|n| HeldDelete {
                href: format!("/cal/{n}.ics"),
                summary: format!("Úkol {n}"),
                local: n == 4,
            })
            .collect(),
        ..Report::default()
    });
    assert!(app.prompt.is_none(), "sám se dotaz neotevře");
    assert!(shows(app, "Úkoly: 4 smazání čekají na potvrzení"));
    click(app, "Úkoly: 4 smazání čekají na potvrzení");
    assert!(matches!(app.prompt, Some(Prompt::ConfirmTasks { .. })));
    assert!(shows(app, "Smaže se v kalendáři: Úkol 1, Úkol 2, Úkol 3"));
    assert!(shows(app, "Označí se jako zrušené v poznámkách: Úkol 4"));
    // Nadpis i tlačítko říkají, co se stane; o samotném mazání nemluví.
    assert!(shows(app, "Potvrdit zrušení a smazání úkolů"));
    assert!(shows(app, "Potvrdit a synchronizovat"));
    assert!(!shows(app, "Smazat a synchronizovat"));
    assert!(shows(
        app,
        "Když to odložíš, nic se nezmění a dotaz zůstane ve stavovém řádku."
    ));
    // Bezpečné tlačítko nic neruší, jen odkládá, a Enter patří jemu.
    assert!(shows(app, "Teď ne (Enter)") && !shows(app, "Zrušit"));
    type_text(&mut live, app, "x");
    live.named(app, Named::Enter);
    assert_eq!(app.editor.editor().text(), "ab\n", "nic se nezapsalo");
    assert!(app.prompt.is_none(), "Enter dotaz na mazání jen zavřel");
    assert!(!app.caldav_running(), "a nic nespustil");
    // Po zavření se klávesnice vrátí editoru.
    type_text(&mut live, app, "c");
    assert_eq!(app.editor.editor().text(), "ab\nc");

    // Soubory (WebDAV): totéž.
    app.sync.last = Some((
        "10:00".to_owned(),
        Ok(samar_sync::engine::Report {
            held_deletes: (1..=5).map(|n| format!("n{n}.md")).collect(),
            held_local: vec!["n5.md".to_owned()],
            ..samar_sync::engine::Report::default()
        }),
    ));
    assert!(app.prompt.is_none(), "sám se dotaz neotevře");
    click(app, "Sync: 5 smazání čeká na potvrzení");
    assert!(matches!(app.prompt, Some(Prompt::ConfirmSync { .. })));
    // Dotaz říká, kde se co smaže.
    assert!(shows(
        app,
        "Smaže se na serveru: n1.md, n2.md, n3.md, n4.md"
    ));
    assert!(shows(
        app,
        "Smaže se v tomto počítači (kopie zůstane v .samar/sync-trash): n5.md"
    ));
    assert!(shows(app, "Teď ne (Enter)"));
    type_text(&mut live, app, "x");
    live.named(app, Named::Enter);
    assert_eq!(app.editor.editor().text(), "ab\nc", "nic se nezapsalo");
    assert!(app.prompt.is_none() && !app.sync_running());
    // Esc dotaz zavře a do poznámky taky nic nenapíše.
    click(app, "Sync: 5 smazání čeká na potvrzení");
    live.named(app, Named::Escape);
    assert!(app.prompt.is_none());
    assert_eq!(app.editor.editor().text(), "ab\nc");
}
