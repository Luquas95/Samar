//! Plocha Domů (ADR 0058): rozložení widgetů a data, která widgety na Androidu ukazují.
//!
//! Model plochy, soubor `.samar/dashboards/<název>.toml` a pravidla mřížky jsou v jádru
//! (`samar_core::dashboard`), stejně jako na počítači; Kotlin drží jen poslední přečtený tvar.
//! Každá úprava je jedna operace nad souborem: přečíst, změnit pravidly jádra, zapsat. Neznámé
//! widgety, jejich volby a neznámé klíče souboru tak projdou beze změny a plocha upravená na
//! Androidu je na počítači stejná (a naopak). Poškozený soubor se nepřepíše tiše: čtení vrátí
//! výchozí plochu se stavem `corrupt` a první úprava soubor odloží vedle (`backup`).

use samar_core::dashboard::{
    self, Dashboard, FileState, KINDS, KindInfo, MAX_WIDGETS, Rect, Widget, WidgetKind,
};
use samar_core::{TextFormat, VaultConfig};
use serde::Deserialize;

use crate::dto::{
    CodeBlockDto, DashboardDto, DashboardWidgetDto, ExcerptLineDto, NoteExcerptDto, RecentNoteDto,
    StartupPageDto, WidgetKindDto,
};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};

/// Úprava plochy z Kotlinu (`dashboardEdit`, JSON s polem `op`). Operace nad existujícím
/// widgetem nesou jeho `index` a `kind` z posledního čtení: když se soubor mezitím změnil
/// (synchronizace, počítač) a na místě je jiný widget, úprava se neprovede (chyba `changed`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum DashboardOp {
    /// Přidat widget druhu `kind` na první volné místo.
    Add {
        kind: String,
    },
    Remove {
        index: usize,
        kind: String,
    },
    /// Přesun nebo změna velikosti (sloupec, řádek, šířka, výška; čísla mimo mřížku se oříznou).
    /// Bez uložení (`save` = false) je to náhled během tažení: widget zůstane na místě a ostatní
    /// se mu vyhnou.
    Place {
        index: usize,
        kind: String,
        x: i64,
        y: i64,
        w: i64,
        h: i64,
    },
    /// Přesun v pořadí čtení (jeden sloupec na telefonu, tlačítka nahoru a dolů).
    Reorder {
        index: usize,
        kind: String,
        position: usize,
    },
    /// Volba widgetu jako text (prázdný text volbu odebere, `index`, `depth`, `count` = číslo).
    Set {
        index: usize,
        kind: String,
        key: String,
        value: String,
    },
    /// „Vrátit výchozí“: výchozí plocha Domů (jiná plocha prázdná).
    Reset,
}

/// Nejvíc nedávných poznámek, které `recentNotes` vrátí.
const RECENT_MAX: usize = 200;
/// Šířka, na kterou se řádky úryvku nezalamují (zalamuje Kotlin podle dlaždice).
const NO_WRAP: usize = 100_000;

/// Název plochy = název souboru bez přípony: jen písmena, číslice, `-` a `_`.
fn check_name(name: &str) -> FfiResult<()> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(FfiError::invalid(format!(
            "Neplatný název plochy „{name}“."
        )))
    }
}

/// Přečte plochu `name` jako aplikace na počítači (`load_home`): bez souboru výchozí plocha
/// Domů (jiná plocha prázdná), poškozený soubor výchozí plocha a stav `Corrupt`.
fn load(state: &VaultState, name: &str) -> FfiResult<(Dashboard, FileState)> {
    check_name(name)?;
    let (mut board, file) = dashboard::read(&dashboard::path(&state.vault, name));
    if name != dashboard::HOME && file == FileState::Missing {
        board = Dashboard::empty(name);
    }
    Ok((board, file))
}

fn kind_dto(info: &KindInfo, config: &VaultConfig) -> WidgetKindDto {
    WidgetKindDto {
        id: info.id.to_owned(),
        name: info.name.to_owned(),
        description: info.description.to_owned(),
        module: info.module.map(str::to_owned),
        enabled: module_on(config, info.module),
        w: info.size.0,
        h: info.size.1,
        min_w: info.min.0,
        min_h: info.min.1,
    }
}

fn module_on(config: &VaultConfig, module: Option<&str>) -> bool {
    module.is_none_or(|id| super::modules::enabled(config, id))
}

fn widget_dto(
    index: usize,
    widget: &Widget,
    before: Option<usize>,
    config: &VaultConfig,
) -> DashboardWidgetDto {
    let known = widget.known();
    let info = known.map(WidgetKind::info);
    let (min_w, min_h) = widget.min_size();
    DashboardWidgetDto {
        index,
        kind: widget.kind.clone(),
        known: known.is_some(),
        title: widget.title(),
        module: info.and_then(|info| info.module).map(str::to_owned),
        enabled: module_on(config, info.and_then(|info| info.module)),
        x: widget.rect.x,
        y: widget.rect.y,
        w: widget.rect.w,
        h: widget.rect.h,
        min_w,
        min_h,
        options: serde_json::to_value(&widget.options)
            .unwrap_or_else(|_| serde_json::Value::Object(serde_json::Map::new())),
        note_path: widget.note_path(),
        task_query: (known == Some(WidgetKind::Tasks)).then(|| widget.task_query()),
        before,
    }
}

fn board_dto(
    state: &VaultState,
    name: &str,
    board: &Dashboard,
    file: &FileState,
    backup: Option<String>,
    added: Option<usize>,
    origin: Option<&[Option<usize>]>,
) -> DashboardDto {
    let config = &lock(&state.config).config;
    DashboardDto {
        name: name.to_owned(),
        title: board.name.clone(),
        file: match file {
            FileState::Missing => "missing",
            FileState::Loaded => "loaded",
            FileState::Corrupt(_) => "corrupt",
        }
        .to_owned(),
        error: match file {
            FileState::Corrupt(error) => Some(error.clone()),
            _ => None,
        },
        backup,
        added,
        columns: dashboard::COLUMNS,
        max_rows: dashboard::MAX_ROWS,
        max_widgets: MAX_WIDGETS,
        full: board.is_full(),
        rows: board.rows(),
        order: board.order(),
        widgets: board
            .widgets
            .iter()
            .enumerate()
            .map(|(index, widget)| {
                let before =
                    origin.map_or(Some(index), |origin| origin.get(index).copied().flatten());
                widget_dto(index, widget, before, config)
            })
            .collect(),
        kinds: KINDS.iter().map(|info| kind_dto(info, config)).collect(),
        today_query: dashboard::task_query("today", ""),
    }
}

/// `dashboardRead()`: plocha `name` (Domů = `home`) s widgety, pořadím čtení a nabídkou druhů.
pub fn read(state: &VaultState, name: &str) -> FfiResult<DashboardDto> {
    let (board, file) = load(state, name)?;
    Ok(board_dto(state, name, &board, &file, None, None, None))
}

/// Widget `index`, jen když je pořád druhu `kind` (jinak se soubor mezitím změnil).
fn checked(board: &Dashboard, index: usize, kind: &str) -> FfiResult<Rect> {
    match board.widgets.get(index) {
        Some(widget) if widget.kind == kind => Ok(widget.rect),
        _ => Err(FfiError::new(
            ErrorCode::Changed,
            "Plocha se mezitím změnila (třeba synchronizací). Ukazuji ji znovu, zkuste úpravu ještě jednou.",
        )),
    }
}

fn to_u16(value: i64) -> u16 {
    u16::try_from(value.clamp(0, i64::from(u16::MAX))).unwrap_or(u16::MAX)
}

/// `dashboardEdit()`: provede úpravu `op` na ploše `name`. S `save` ji zapíše do souboru
/// (poškozený soubor nejdřív odloží vedle, cesta v `backup`), bez `save` vrátí jen náhled.
pub fn edit(
    state: &VaultState,
    name: &str,
    op: DashboardOp,
    save: bool,
) -> FfiResult<DashboardDto> {
    let (mut board, mut file) = load(state, name)?;
    let mut added = None;
    // Odkud který widget přišel (pořadí před úpravou), viz `DashboardWidgetDto::before`.
    let mut origin: Vec<Option<usize>> = (0..board.widgets.len()).map(Some).collect();
    match op {
        DashboardOp::Add { kind } => {
            let known = WidgetKind::from_id(&kind)
                .ok_or_else(|| FfiError::invalid(format!("Neznámý druh widgetu „{kind}“.")))?;
            if !module_on(&lock(&state.config).config, known.info().module) {
                return Err(FfiError::invalid(format!(
                    "Widget „{}“ patří vypnutému modulu.",
                    known.info().name
                )));
            }
            added = Some(board.add(known).ok_or_else(|| {
                FfiError::invalid(format!("Plocha má nejvýš {MAX_WIDGETS} widgetů."))
            })?);
            origin.push(None);
        }
        DashboardOp::Remove { index, kind } => {
            checked(&board, index, &kind)?;
            board.remove(index);
            origin.remove(index);
        }
        DashboardOp::Place {
            index,
            kind,
            x,
            y,
            w,
            h,
        } => {
            checked(&board, index, &kind)?;
            let rect = Rect::new(to_u16(x), to_u16(y), to_u16(w), to_u16(h));
            if save {
                board.place(index, rect);
            } else {
                board.place_pinned(index, rect);
            }
        }
        DashboardOp::Reorder {
            index,
            kind,
            position,
        } => {
            checked(&board, index, &kind)?;
            board.reorder(index, position);
        }
        DashboardOp::Set {
            index,
            kind,
            key,
            value,
        } => {
            checked(&board, index, &kind)?;
            if let Some(widget) = board.widgets.get_mut(index) {
                widget.set_option(&key, &value);
            }
        }
        DashboardOp::Reset => {
            board = if name == dashboard::HOME {
                dashboard::default_home()
            } else {
                Dashboard::empty(&board.name)
            };
            origin = vec![None; board.widgets.len()];
        }
    }
    let mut backup = None;
    if save {
        let path = dashboard::path(&state.vault, name);
        let moved = dashboard::write(&path, &board, &file)?;
        backup = moved.map(|moved| {
            moved
                .strip_prefix(state.vault.root())
                .unwrap_or(&moved)
                .to_string_lossy()
                .replace('\\', "/")
        });
        file = FileState::Loaded;
        // Soubor má widgety v pořadí čtení: po uložení platí jeho pořadí.
        let order = board.order();
        added = added.and_then(|index| order.iter().position(|&i| i == index));
        origin = order
            .iter()
            .map(|&i| origin.get(i).copied().flatten())
            .collect();
        let mut widgets: Vec<Option<Widget>> = std::mem::take(&mut board.widgets)
            .into_iter()
            .map(Some)
            .collect();
        board.widgets = order
            .iter()
            .filter_map(|&i| widgets.get_mut(i).and_then(Option::take))
            .collect();
    }
    Ok(board_dto(
        state,
        name,
        &board,
        &file,
        backup,
        added,
        Some(&origin),
    ))
}

/// `recentNotes()`: poznámky podle poslední úpravy (widget Nedávné poznámky, souhrn v hlavičce).
pub fn recent_notes(state: &VaultState, limit: usize) -> FfiResult<Vec<RecentNoteDto>> {
    let notes = lock(&state.index).recent_notes(limit.min(RECENT_MAX))?;
    Ok(notes
        .into_iter()
        .map(|note| {
            let folder = note
                .path
                .rsplit_once('/')
                .map(|(folder, _)| folder.to_owned())
                .unwrap_or_default();
            RecentNoteDto {
                title: dashboard::note_name(&note.path).to_owned(),
                folder,
                mtime_ms: note.mtime_ns / 1_000_000,
                path: note.path,
            }
        })
        .collect())
}

/// `noteExcerpt()`: úryvek poznámky `note` (`.md` lze vynechat), nebo jejího oddílu `heading`,
/// jako řádky náhledu (stejně jako náhled odkazu a widget na počítači). `None` = poznámka není.
pub fn note_excerpt(
    state: &VaultState,
    note: &str,
    heading: Option<&str>,
) -> FfiResult<Option<NoteExcerptDto>> {
    let target = dashboard::note_path(note);
    let heading = heading.map(str::trim).filter(|h| !h.is_empty());
    let excerpt = lock(&state.index).excerpt("", &target, heading, None)?;
    Ok(excerpt.map(|excerpt| {
        let mut lines = samar_md::display_lines(&excerpt.text, NO_WRAP);
        samar_md::drop_leading_title(&mut lines, &excerpt.title);
        NoteExcerptDto {
            empty: excerpt.text.trim().is_empty(),
            path: excerpt.path,
            title: excerpt.title,
            fragment_missing: excerpt.fragment_missing,
            lines: lines
                .into_iter()
                .map(|(text, bold)| ExcerptLineDto { text, bold })
                .collect(),
        }
    }))
}

/// `noteBlock()`: `index`. blok kódu (od 1) poznámky `note` (widget Blok). `None` = poznámka
/// tolik bloků nemá; neexistující poznámka je chyba `not_found`.
pub fn note_block(state: &VaultState, note: &str, index: usize) -> FfiResult<Option<CodeBlockDto>> {
    let path = dashboard::note_path(note);
    let file = state.vault.resolve_note(&path)?;
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(FfiError::new(
                ErrorCode::NotFound,
                format!("Poznámka „{path}“ neexistuje."),
            ));
        }
        Err(error) => return Err(error.into()),
    };
    Ok(
        samar_md::nth_code_block(&text, index).map(|block| CodeBlockDto {
            path,
            language: block.language,
            source: block.source,
        }),
    )
}

/// `appendToNote()`: rychlý zápis. Připíše `text` na konec poznámky `path` na nový řádek
/// (chybějící poznámku i se složkami založí, prázdnou) a vrátí její cestu. Konce řádků a BOM
/// souboru zůstanou, jak byly.
pub fn append_to_note(state: &VaultState, path: &str, text: &str) -> FfiResult<String> {
    if text.trim().is_empty() {
        return Err(FfiError::invalid("Rychlý zápis je prázdný."));
    }
    let path = dashboard::note_path(path);
    let file = state.vault.resolve_note(&path)?;
    if !file.is_file() {
        state.vault.create_note(&path)?;
    }
    let raw = std::fs::read_to_string(&file)?;
    let (content, format): (String, TextFormat) = TextFormat::decode(&raw);
    let encoded = format.encode(&dashboard::appended(&content, text));
    samar_core::write_atomic(&file, encoded.as_bytes())?;
    let _ = lock(&state.index).update_file(&path);
    Ok(path)
}

/// `startupPage()`: co otevřít po otevření vaultu („Při spuštění otevřít“, stejné pravidlo jako
/// na počítači, `samar_settings::startup_choice`).
pub fn startup_page(state: &VaultState) -> StartupPageDto {
    let loaded = lock(&state.config);
    let (value, source) = loaded.layers.value(&samar_settings::startup_setting());
    let homepage = loaded.config.homepage_note(&state.vault);
    let value = value.as_text();
    let explicit = source != samar_core::settings::Source::Default;
    StartupPageDto {
        choice: samar_settings::startup_choice(&value, explicit, homepage.is_some()).to_owned(),
        explicit,
        homepage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    fn kinds(board: &DashboardDto) -> Vec<String> {
        board
            .order
            .iter()
            .map(|&i| board.widgets[i].kind.clone())
            .collect()
    }

    #[test]
    fn without_a_file_the_default_home_is_shown_and_nothing_is_written() {
        let vault = TestVault::new(&[]);
        let board = read(&vault.state, "home").unwrap();
        assert_eq!(board.file, "missing");
        assert_eq!(
            kinds(&board),
            ["daily-note", "tasks", "recent", "calendar", "quick-note"]
        );
        assert_eq!(board.columns, 12);
        assert_eq!(board.kinds.len(), KINDS.len());
        assert_eq!(
            board.widgets[1].task_query.as_deref(),
            Some(board.today_query.as_str())
        );
        assert!(!dashboard::path(&vault.state.vault, "home").exists());
        // Jiná plocha bez souboru je prázdná.
        assert!(read(&vault.state, "prace").unwrap().widgets.is_empty());
    }

    #[test]
    fn edits_are_written_and_read_back_like_on_the_desktop() {
        let vault = TestVault::new(&[]);
        let add = |kind: &str| DashboardOp::Add { kind: kind.into() };
        let board = edit(&vault.state, "home", add("search"), true).unwrap();
        let added = board.added.unwrap();
        assert_eq!(board.widgets[added].kind, "search");
        assert_eq!(board.file, "loaded");
        let file = dashboard::path(&vault.state.vault, "home");
        let (on_disk, _) = dashboard::read(&file);
        assert_eq!(on_disk.widgets.len(), 6);

        let set = DashboardOp::Set {
            index: added,
            kind: "search".into(),
            key: "query".into(),
            value: "samar".into(),
        };
        let board = edit(&vault.state, "home", set, true).unwrap();
        assert_eq!(board.widgets[added].title, "Hledání · samar");
        assert_eq!(board.widgets[added].options["query"], "samar");

        let up = DashboardOp::Reorder {
            index: added,
            kind: "search".into(),
            position: 0,
        };
        let board = edit(&vault.state, "home", up, true).unwrap();
        // Uložená plocha má widgety v pořadí čtení: hledání je teď první a `before` říká,
        // odkud přišlo (aplikace podle toho přenese stav dlaždic).
        assert_eq!(board.order, (0..6).collect::<Vec<_>>());
        assert_eq!(board.widgets[0].kind, "search");
        assert_eq!(board.widgets[0].before, Some(added));
        let mut before: Vec<usize> = board.widgets.iter().filter_map(|w| w.before).collect();
        before.sort_unstable();
        assert_eq!(before, (0..6).collect::<Vec<_>>());
        // Čtení vrací stejné pořadí jako úprava, takže další úprava pořadí z ní platí.
        assert_eq!(kinds(&read(&vault.state, "home").unwrap()), kinds(&board));

        let remove = DashboardOp::Remove {
            index: 0,
            kind: "search".into(),
        };
        let board = edit(&vault.state, "home", remove, true).unwrap();
        assert_eq!(board.widgets.len(), 5);
        assert!(
            board
                .widgets
                .iter()
                .all(|w| w.before.is_some_and(|b| b > 0))
        );

        let board = edit(&vault.state, "home", DashboardOp::Reset, true).unwrap();
        assert_eq!(
            kinds(&board),
            ["daily-note", "tasks", "recent", "calendar", "quick-note"]
        );
        assert!(board.widgets.iter().all(|w| w.before.is_none()));
    }

    #[test]
    fn a_preview_does_not_write_and_a_place_is_clamped() {
        let vault = TestVault::new(&[]);
        let place = || DashboardOp::Place {
            index: 4,
            kind: "quick-note".into(),
            x: i64::MAX,
            y: i64::MIN,
            w: 0,
            h: i64::MAX,
        };
        let preview = edit(&vault.state, "home", place(), false).unwrap();
        assert!(!dashboard::path(&vault.state.vault, "home").exists());
        let widget = &preview.widgets[4];
        assert!(widget.x + widget.w <= 12, "{widget:?}");
        assert!(widget.w >= widget.min_w && widget.h <= dashboard::MAX_ROWS);
        let saved = edit(&vault.state, "home", place(), true).unwrap();
        assert_eq!(saved.file, "loaded");
        assert!(dashboard::path(&vault.state.vault, "home").exists());
    }

    #[test]
    fn a_stale_index_or_a_bad_op_changes_nothing() {
        let vault = TestVault::new(&[]);
        let stale = DashboardOp::Remove {
            index: 0,
            kind: "tasks".into(),
        };
        assert_eq!(
            edit(&vault.state, "home", stale, true).unwrap_err().code,
            ErrorCode::Changed
        );
        let missing = DashboardOp::Remove {
            index: 99,
            kind: "tasks".into(),
        };
        assert_eq!(
            edit(&vault.state, "home", missing, true).unwrap_err().code,
            ErrorCode::Changed
        );
        let unknown = DashboardOp::Add {
            kind: "pocasi".into(),
        };
        assert!(edit(&vault.state, "home", unknown, true).is_err());
        for name in ["", "../x", "a/b", "a.b", &"x".repeat(65)] {
            assert_eq!(
                read(&vault.state, name).unwrap_err().code,
                ErrorCode::InvalidArgument,
                "{name}"
            );
        }
        assert!(!dashboard::path(&vault.state.vault, "home").exists());
    }

    #[test]
    fn a_full_board_refuses_more_widgets() {
        let vault = TestVault::new(&[]);
        let text =
            "[[widget]]\nkind = \"search\"\nx = 0\ny = 0\nw = 1\nh = 1\n".repeat(MAX_WIDGETS);
        let file = dashboard::path(&vault.state.vault, "home");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &text).unwrap();
        let board = read(&vault.state, "home").unwrap();
        assert!(board.full);
        let error = edit(
            &vault.state,
            "home",
            DashboardOp::Add {
                kind: "recent".into(),
            },
            true,
        )
        .unwrap_err();
        assert!(error.message.contains("200"), "{}", error.message);
        assert_eq!(dashboard::read(&file).0.widgets.len(), MAX_WIDGETS);
    }

    #[test]
    fn unknown_widgets_survive_an_edit_and_a_corrupt_file_is_kept_aside() {
        let vault = TestVault::new(&[]);
        let file = dashboard::path(&vault.state.vault, "home");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "barva = \"modrá\"\n[[widget]]\nkind = \"pocasi\"\nx = 0\ny = 0\nw = 3\nh = 2\n[widget.options]\nmesto = \"Brno\"\n",
        )
        .unwrap();
        let board = read(&vault.state, "home").unwrap();
        assert!(!board.widgets[0].known);
        assert_eq!(board.widgets[0].title, "Neznámý widget „pocasi“");
        edit(
            &vault.state,
            "home",
            DashboardOp::Add {
                kind: "recent".into(),
            },
            true,
        )
        .unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(
            written.contains("pocasi") && written.contains("Brno") && written.contains("modrá")
        );

        std::fs::write(&file, "[[widget]\nnesmysl").unwrap();
        let corrupt = read(&vault.state, "home").unwrap();
        assert_eq!(corrupt.file, "corrupt");
        assert!(corrupt.error.is_some());
        assert_eq!(corrupt.widgets.len(), 5);
        let saved = edit(
            &vault.state,
            "home",
            DashboardOp::Add {
                kind: "search".into(),
            },
            true,
        )
        .unwrap();
        assert_eq!(saved.file, "loaded");
        assert_eq!(
            saved.backup.as_deref(),
            Some(".samar/dashboards/home.toml.poskozeny")
        );
    }

    #[test]
    fn widgets_of_a_disabled_module_are_marked_and_not_added() {
        let vault = TestVault::new(&[]);
        vault.configure("[modules]\ntasks = false\n");
        let board = read(&vault.state, "home").unwrap();
        let tasks = board.widgets.iter().find(|w| w.kind == "tasks").unwrap();
        assert!(!tasks.enabled);
        assert!(
            !board
                .kinds
                .iter()
                .find(|k| k.id == "tasks")
                .unwrap()
                .enabled
        );
        assert!(
            board
                .kinds
                .iter()
                .find(|k| k.id == "recent")
                .unwrap()
                .enabled
        );
        let add = DashboardOp::Add {
            kind: "tasks".into(),
        };
        assert!(edit(&vault.state, "home", add, true).is_err());
    }

    #[test]
    fn ops_parse_from_json() {
        let op: DashboardOp = serde_json::from_str(
            r#"{"op":"place","index":1,"kind":"tasks","x":-3,"y":2,"w":4,"h":3}"#,
        )
        .unwrap();
        assert_eq!(
            op,
            DashboardOp::Place {
                index: 1,
                kind: "tasks".into(),
                x: -3,
                y: 2,
                w: 4,
                h: 3
            }
        );
        let op: DashboardOp = serde_json::from_str(r#"{"op":"reset"}"#).unwrap();
        assert_eq!(op, DashboardOp::Reset);
        assert!(serde_json::from_str::<DashboardOp>(r#"{"op":"smazat"}"#).is_err());
    }

    #[test]
    fn widget_data_comes_from_the_index_and_the_notes() {
        let vault = TestVault::new(&[
            (
                "Plán.md",
                "# Plán\n\nPrvní **odstavec**.\n\n## Cíl\n\nHotovo.\n",
            ),
            (
                "Stav.md",
                "Text\n\n```mermaid\ngraph TD\nA-->B\n```\n\n```tasks\nnot done\n```\n",
            ),
        ]);
        crate::api::vault::sync_index(&vault.state, false).unwrap();
        let recent = recent_notes(&vault.state, 10).unwrap();
        assert_eq!(recent.len(), 2);
        assert!(recent.iter().all(|n| n.mtime_ms > 0 && n.folder.is_empty()));
        assert!(recent_notes(&vault.state, usize::MAX).unwrap().len() <= RECENT_MAX);
        assert!(recent_notes(&vault.state, 0).unwrap().is_empty());

        let excerpt = note_excerpt(&vault.state, "Plán", None).unwrap().unwrap();
        assert_eq!(excerpt.title, "Plán");
        assert_eq!(excerpt.lines[0].text, "První odstavec.");
        let section = note_excerpt(&vault.state, "Plán.md", Some("Cíl"))
            .unwrap()
            .unwrap();
        assert!(section.lines.iter().any(|l| l.text == "Hotovo."));
        assert!(note_excerpt(&vault.state, "Chybí", None).unwrap().is_none());

        let block = note_block(&vault.state, "Stav", 1).unwrap().unwrap();
        assert_eq!(block.language, "mermaid");
        assert_eq!(block.source, "graph TD\nA-->B");
        assert_eq!(
            note_block(&vault.state, "Stav", 2)
                .unwrap()
                .unwrap()
                .language,
            "tasks"
        );
        assert!(note_block(&vault.state, "Stav", 3).unwrap().is_none());
        assert!(note_block(&vault.state, "Stav", 0).unwrap().is_none());
        assert_eq!(
            note_block(&vault.state, "Chybí", 1).unwrap_err().code,
            ErrorCode::NotFound
        );
        assert!(note_block(&vault.state, "../mimo", 1).is_err());
    }

    #[test]
    fn quick_notes_are_appended_and_missing_notes_created() {
        let vault = TestVault::new(&[("Inbox.md", "\u{feff}a\r\nb")]);
        assert_eq!(
            append_to_note(&vault.state, "Inbox", "c").unwrap(),
            "Inbox.md"
        );
        assert_eq!(vault.read("Inbox.md"), "\u{feff}a\r\nb\r\nc\r\n");
        let path = append_to_note(&vault.state, "Deník/2026-12-23.md", "ahoj").unwrap();
        assert_eq!(vault.read(&path), "ahoj\n");
        assert!(append_to_note(&vault.state, "Inbox", "  ").is_err());
        assert!(append_to_note(&vault.state, "../mimo", "x").is_err());
    }

    #[test]
    fn startup_follows_the_shared_rule() {
        let vault = TestVault::new(&[("Domov.md", "# Domov")]);
        let page = startup_page(&vault.state);
        assert_eq!((page.choice.as_str(), page.explicit), ("home", false));
        vault.configure("homepage = \"Domov\"\n");
        let page = startup_page(&vault.state);
        assert_eq!(page.choice, "note");
        assert_eq!(page.homepage.as_deref(), Some("Domov.md"));
        vault.configure("homepage = \"Domov\"\nstartup = \"daily\"\n");
        let page = startup_page(&vault.state);
        assert_eq!((page.choice.as_str(), page.explicit), ("daily", true));
    }
}
