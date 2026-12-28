//! Poznámky a soubory: čtení, uložení s hlídáním cizích změn, založení, přejmenování, koš.
//!
//! Index se po každé změně z aplikace aktualizuje hned (chyba indexu se nehlásí, index je cache
//! a další `syncIndex` ho srovná). Změny z jiných programů (Syncthing, synchronizace) srovná
//! až `syncIndex`.

use samar_core::{Conflict, External, NoteSession, SaveError};

use crate::dto::{CreatedNote, NoteContent, RenamePlanDto, RenameResult, SaveResult};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};

fn require_note_path(path: &str) -> FfiResult<()> {
    if path.to_lowercase().ends_with(".md") && path.len() > 3 {
        Ok(())
    } else {
        Err(FfiError::invalid(format!(
            "„{path}“ není poznámka (cesta musí končit .md)."
        )))
    }
}

/// Cesta po přesunu `from` na `to` (soubor sám nebo cokoli uvnitř přesouvané složky).
pub(crate) fn moved_path(path: &str, from: &str, to: &str) -> Option<String> {
    if path == from {
        return Some(to.to_owned());
    }
    path.strip_prefix(from)
        .filter(|rest| rest.starts_with('/'))
        .map(|rest| format!("{to}{rest}"))
}

/// `readNote()`: přečte poznámku a zapamatuje si její obsah pro hlídání změn.
/// Neexistující poznámka (třeba smazaná mimo aplikaci) je chyba `not_found` s českou zprávou
/// a z indexu se rovnou odstraní, aby ji hledání dál nenabízelo.
pub fn read(state: &VaultState, path: &str) -> FfiResult<NoteContent> {
    let (session, text) = NoteSession::open(&state.vault, path).map_err(|error| {
        let error = FfiError::from(error);
        if error.code != ErrorCode::NotFound {
            return error;
        }
        let _ = lock(&state.index).remove_file(path);
        FfiError::new(
            ErrorCode::NotFound,
            format!("Poznámka „{path}“ neexistuje (smazaná nebo přesunutá mimo aplikaci)."),
        )
    })?;
    let format = session.format();
    lock(&state.sessions).insert(path.to_owned(), session);
    Ok(NoteContent {
        path: path.to_owned(),
        text,
        bom: format.bom,
        crlf: format.crlf,
    })
}

/// `saveNote()`: uloží text. Bez `overwrite` se zastaví, změnil-li soubor mezitím jiný program
/// (`saved: false` a druh konfliktu); s `overwrite` přepíše disk (i znovu založí smazaný soubor).
pub fn save(state: &VaultState, path: &str, text: &str, overwrite: bool) -> FfiResult<SaveResult> {
    let mut sessions = lock(&state.sessions);
    if !sessions.contains_key(path) {
        // Poznámka nečtená přes `readNote` (např. právě založená): začne se tím, co je na disku.
        let (session, _) = NoteSession::open(&state.vault, path)?;
        sessions.insert(path.to_owned(), session);
    }
    let Some(session) = sessions.get_mut(path) else {
        return Err(FfiError::internal("Relace poznámky zmizela."));
    };
    let result = if overwrite {
        session.save_overwriting(text)
    } else {
        session.save(text)
    };
    drop(sessions);
    match result {
        Ok(()) => {
            let _ = lock(&state.index).update_file(path);
            Ok(SaveResult {
                saved: true,
                conflict: None,
            })
        }
        Err(SaveError::Conflict(conflict)) => Ok(SaveResult {
            saved: false,
            conflict: Some(
                match conflict {
                    Conflict::Modified => "modified",
                    Conflict::Deleted => "deleted",
                }
                .to_owned(),
            ),
        }),
        Err(SaveError::Vault(error)) => Err(error.into()),
    }
}

/// `checkExternal()`: změnil se soubor od posledního čtení nebo uložení? Poznámka, kterou
/// aplikace nečetla, je `unchanged`.
pub fn check_external(state: &VaultState, path: &str) -> FfiResult<String> {
    let sessions = lock(&state.sessions);
    let status = match sessions.get(path).map(NoteSession::check_external) {
        None | Some(External::Unchanged) => "unchanged",
        Some(External::Modified) => "modified",
        Some(External::Deleted) => "deleted",
    };
    Ok(status.to_owned())
}

/// `createNote()`: založí prázdnou poznámku a vrátí šablonu, která k ní patří podle pravidel.
pub fn create(state: &VaultState, path: &str) -> FfiResult<CreatedNote> {
    require_note_path(path)?;
    state.vault.create_note(path)?;
    let _ = lock(&state.index).update_file(path);
    let (template, _warnings) = lock(&state.config).config.template_for(path);
    Ok(CreatedNote {
        path: path.to_owned(),
        template,
    })
}

/// `createFolder()`.
pub fn create_folder(state: &VaultState, path: &str) -> FfiResult<()> {
    Ok(state.vault.create_folder(path)?)
}

/// `planRename()`: náhled přejmenování s přepisem odkazů; na disku nic nemění.
pub fn plan_rename(state: &VaultState, from: &str, to: &str) -> FfiResult<RenamePlanDto> {
    let plan = samar_index::plan_rename(&state.vault, from, to)?;
    let dto = RenamePlanDto {
        from: from.to_owned(),
        to: to.to_owned(),
        changed_notes: plan.paths(),
        ambiguous: plan.ambiguous.clone(),
    };
    *lock(&state.rename_plan) = Some(plan);
    Ok(dto)
}

/// `renameEntry()`: přejmenuje nebo přesune soubor či složku; s `update_links` přepíše odkazy.
/// Otevřené poznámky se přesunou s ním; poznámky v `updated` musí Kotlin načíst znovu.
pub fn rename(
    state: &VaultState,
    from: &str,
    to: &str,
    update_links: bool,
) -> FfiResult<RenameResult> {
    // Plán z `planRename()` pro tytéž cesty se použije jednou; jinak (např. „Vrátit“) nový.
    let planned = lock(&state.rename_plan)
        .take()
        .filter(|plan| plan.rename.as_ref() == Some(&(from.to_owned(), to.to_owned())));
    let updated = if update_links {
        let plan = match planned {
            Some(plan) => plan,
            None => samar_index::plan_rename(&state.vault, from, to)?,
        };
        samar_index::apply_plan(&state.vault, &plan)?.updated
    } else {
        state.vault.rename(from, to)?;
        Vec::new()
    };
    // Historie verzí jde s poznámkou (i s celou složkou) jako na desktopu, jinak by se po
    // přejmenování ztratila. Přejmenování samo už proběhlo, chyba historie ho nevrací.
    let _ = samar_core::history::move_history(&state.vault, from, to);
    {
        let mut sessions = lock(&state.sessions);
        let moved: Vec<(String, String)> = sessions
            .keys()
            .filter_map(|path| Some((path.clone(), moved_path(path, from, to)?)))
            .collect();
        for (old, new) in moved {
            if let Some(mut session) = sessions.remove(&old)
                && session.moved_to(&state.vault, &new).is_ok()
            {
                sessions.insert(new, session);
            }
        }
    }
    let _ = lock(&state.index).sync(&state.vault, &|_| {});
    Ok(RenameResult { updated })
}

/// `deletesDirectly()`: maže se přímo, bez koše Samaru (`[files] delete-to = "direct"`, jde zapnout
/// jen v nastavení pro všechny vaulty)? Aplikace podle toho mění texty a nenabízí „Vrátit“.
pub fn deletes_directly(state: &VaultState) -> bool {
    lock(&state.config).config.delete_mode() == samar_core::DeleteMode::Direct
}

/// `trashEntry()`: smaže soubor nebo složku podle `[files] delete-to`: do koše (na Androidu je
/// koš vždy `.samar/trash` ve vaultu), nebo při `direct` přímo, bez kopie v koši Samaru.
pub fn trash(state: &VaultState, path: &str) -> FfiResult<()> {
    let mode = lock(&state.config).config.delete_mode();
    state.vault.delete(path, mode)?;
    lock(&state.sessions).retain(|open, _| moved_path(open, path, path).is_none());
    let _ = lock(&state.index).sync(&state.vault, &|_| {});
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn a_note_saves_until_another_program_changes_it() {
        let vault = TestVault::new(&[("a.md", "první")]);
        let note = read(&vault.state, "a.md").expect("čtení");
        assert_eq!(note.text, "první");
        let saved = save(&vault.state, "a.md", "druhá", false).expect("uložení");
        assert!(saved.saved);
        vault.write("a.md", "cizí změna");
        assert_eq!(
            check_external(&vault.state, "a.md").as_deref(),
            Ok("modified")
        );
        let blocked = save(&vault.state, "a.md", "třetí", false).expect("konflikt");
        assert_eq!(blocked.conflict.as_deref(), Some("modified"));
        let forced = save(&vault.state, "a.md", "třetí", true).expect("přepsání");
        assert!(forced.saved);
        assert_eq!(vault.read("a.md"), "třetí");
    }

    #[test]
    fn created_notes_must_be_markdown_and_new() {
        let vault = TestVault::new(&[("a.md", "")]);
        assert!(create(&vault.state, "Nová.md").is_ok());
        assert!(create(&vault.state, "a.md").is_err());
        assert!(create(&vault.state, "bez-pripony").is_err());
    }

    #[test]
    fn renaming_moves_open_notes_and_rewrites_links() {
        let vault = TestVault::new(&[("a.md", "A"), ("b.md", "[[a]]")]);
        read(&vault.state, "a.md").expect("čtení");
        let plan = plan_rename(&vault.state, "a.md", "Složka/c.md").expect("plán");
        assert_eq!(plan.changed_notes, ["b.md"]);
        let result = rename(&vault.state, "a.md", "Složka/c.md", true).expect("přesun");
        assert_eq!(result.updated, ["b.md"]);
        assert!(
            save(&vault.state, "Složka/c.md", "nové", false)
                .expect("uložení")
                .saved
        );
        assert_eq!(moved_path("X/y.md", "X", "Z"), Some("Z/y.md".to_owned()));
        assert_eq!(moved_path("Xy.md", "X", "Z"), None);
    }

    #[test]
    fn renaming_applies_the_previewed_plan_once_and_checks_it() {
        let vault = TestVault::new(&[("a.md", "A"), ("b.md", "[[a]]")]);
        plan_rename(&vault.state, "a.md", "x.md").expect("plán");
        // Plán z náhledu se provede a spotřebuje (vault se podruhé nečte).
        let result = rename(&vault.state, "a.md", "x.md", true).expect("přejmenování");
        assert_eq!(result.updated, ["b.md"]);
        assert!(lock(&vault.state.rename_plan).is_none());
        assert_eq!(vault.read("b.md"), "[[x]]");

        // Plán jiných cest se nepoužije: přesun si udělá vlastní.
        plan_rename(&vault.state, "b.md", "d.md").expect("plán");
        rename(&vault.state, "x.md", "a.md", true).expect("zpět");
        assert_eq!(vault.read("b.md"), "[[a]]");

        // Poznámka změněná mezi náhledem a provedením: nic se nepřepíše ani nepřesune.
        plan_rename(&vault.state, "a.md", "e.md").expect("plán");
        vault.write("b.md", "[[a]] a ještě něco");
        let error = rename(&vault.state, "a.md", "e.md", true).expect_err("změněno");
        assert_eq!(error.code, ErrorCode::Changed);
        assert_eq!(vault.read("a.md"), "A");
    }

    #[test]
    fn deleting_goes_where_the_setting_says() {
        let vault = TestVault::new(&[("a.md", "A"), ("Složka/b.md", "B"), ("c.md", "C")]);
        let set = |scope: &str, value: serde_json::Value| {
            crate::api::settings::write_setting(&vault.state, scope, "files.delete-to", &value)
        };
        // Koš ve vaultu: kopie zůstane v `.samar/trash`.
        set("vault", serde_json::json!("vault")).expect("zápis");
        assert!(!deletes_directly(&vault.state));
        trash(&vault.state, "c.md").expect("smazání do koše");
        assert_eq!(vault.read(".samar/trash/c.md"), "C");

        // Vault sám přímé mazání nezapne: zápis se odmítne a nic se nezmění.
        let error = set("vault", serde_json::json!("direct")).expect_err("jen pro všechny vaulty");
        assert_eq!(error.code, ErrorCode::InvalidArgument);
        assert!(!deletes_directly(&vault.state));

        // Zapnuté pro všechny vaulty, vault si nechal koš: pořád se maže do koše.
        set("global", serde_json::json!("direct")).expect("zápis");
        assert!(!deletes_directly(&vault.state));

        // Vault bez vlastní volby: soubor i složka zmizí bez kopie v koši.
        set("vault", serde_json::Value::Null).expect("zápis");
        assert!(deletes_directly(&vault.state));
        trash(&vault.state, "a.md").expect("smazání");
        trash(&vault.state, "Složka").expect("smazání složky");
        assert!(!vault.path("a.md").exists());
        assert!(!vault.path("Složka").exists());
        assert!(!vault.path(".samar/trash/a.md").exists());
        assert!(!vault.path(".samar/trash/Složka").exists());
    }

    #[test]
    fn a_missing_note_is_not_found_with_a_czech_message() {
        let vault = TestVault::new(&[("a.md", "A")]);
        let error = read(&vault.state, "Smazaná.md").expect_err("neexistuje");
        assert_eq!(error.code, ErrorCode::NotFound);
        assert!(error.message.contains("„Smazaná.md“ neexistuje"));
    }

    /// Založí jednu verzi historie poznámky `path`.
    fn add_snapshot(vault: &TestVault, path: &str) {
        let dir = vault.path(&format!(".samar/history/{path}"));
        std::fs::create_dir_all(&dir).expect("složka historie");
        std::fs::write(dir.join("2026-01-01T10-00-00.md"), "stará").expect("verze");
    }

    #[test]
    fn renaming_and_moving_keeps_the_version_history() {
        let vault = TestVault::new(&[("a.md", "A"), ("Složka/b.md", "B")]);
        add_snapshot(&vault, "a.md");
        add_snapshot(&vault, "Složka/b.md");
        let history = |path: &str| samar_core::history::snapshots(&vault.state.vault, path).len();

        rename(&vault.state, "a.md", "c.md", false).expect("přejmenování");
        assert_eq!(history("a.md"), 0);
        assert_eq!(history("c.md"), 1);

        rename(&vault.state, "c.md", "Složka/c.md", true).expect("přesun");
        assert_eq!(history("Složka/c.md"), 1);

        rename(&vault.state, "Složka", "Jiná", true).expect("přesun složky");
        assert_eq!(history("Jiná/b.md"), 1);
        assert_eq!(history("Jiná/c.md"), 1);
        assert_eq!(history("Složka/b.md"), 0);
    }
}
