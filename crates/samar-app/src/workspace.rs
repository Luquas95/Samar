//! Otevřený vault a poznámka v editoru: ukládání, reakce na změny z disku a konflikty.
//! Logika je tady bez UI, aby šla testovat na skutečných souborech.

use std::path::Path;

use samar_core::{
    Conflict, EventKind, External, NoteSession, SaveError, Vault, VaultError, VaultEvent,
};

use crate::editor_view::EditorState;

/// Co brání uložení otevřené poznámky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Soubor se změnil nebo zmizel na disku a Samar ho nechce potichu přepsat.
    Conflict(Conflict),
    /// Zápis nebo čtení selhalo (text chyby pro stavový řádek).
    Failed(String),
}

/// Volba uživatele při konfliktu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Zahodit změny v editoru a načíst soubor z disku.
    LoadFromDisk,
    /// Přepsat disk obsahem editoru (nebo smazaný soubor znovu vytvořit).
    OverwriteDisk,
}

/// Výsledek pokusu o uložení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Yes,
    /// Nebylo co ukládat.
    Nothing,
    No,
}

#[derive(Debug)]
pub struct OpenNote {
    session: NoteSession,
    saved_revision: u64,
    problem: Option<Problem>,
}

impl OpenNote {
    pub fn relative(&self) -> &str {
        self.session.relative()
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }
}

#[derive(Debug)]
pub struct Workspace {
    vault: Vault,
    notes: Vec<String>,
    note: Option<OpenNote>,
}

impl Workspace {
    pub fn open(path: &Path) -> Result<Self, VaultError> {
        let vault = Vault::open(path)?;
        let notes = vault.list_notes()?;
        Ok(Self {
            vault,
            notes,
            note: None,
        })
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    pub fn note(&self) -> Option<&OpenNote> {
        self.note.as_ref()
    }

    /// Má editor změny, které nejsou na disku?
    pub fn is_dirty(&self, editor: &EditorState) -> bool {
        self.note
            .as_ref()
            .is_some_and(|note| note.saved_revision != editor.editor().revision())
    }

    /// Má se plánovat automatické uložení? Ne, dokud je potřeba vyřešit konflikt nebo chybu.
    pub fn can_autosave(&self) -> bool {
        self.note
            .as_ref()
            .is_some_and(|note| note.problem.is_none())
    }

    /// Otevře poznámku v editoru. Rozpracovanou poznámku nejdřív uloží; nejde-li to,
    /// zůstane otevřená a vrátí se důvod.
    pub fn open_note(&mut self, relative: &str, editor: &mut EditorState) -> Result<(), String> {
        if self
            .note
            .as_ref()
            .is_some_and(|note| note.relative() == relative)
        {
            return Ok(());
        }
        if self.is_dirty(editor) && self.save(editor) == Saved::No {
            return Err(
                "Rozpracovanou poznámku nejde uložit, nejdřív vyřeš problém ve stavovém řádku."
                    .into(),
            );
        }
        let (session, text) =
            NoteSession::open(&self.vault, relative).map_err(|e| e.to_string())?;
        editor.replace_text(&text);
        self.note = Some(OpenNote {
            session,
            saved_revision: editor.editor().revision(),
            problem: None,
        });
        Ok(())
    }

    /// Uloží otevřenou poznámku, pokud má neuložené změny.
    pub fn save(&mut self, editor: &EditorState) -> Saved {
        if !self.is_dirty(editor) {
            return Saved::Nothing;
        }
        let Some(note) = self.note.as_mut() else {
            return Saved::Nothing;
        };
        let revision = editor.editor().revision();
        match note.session.save(&editor.editor().text()) {
            Ok(()) => {
                note.saved_revision = revision;
                note.problem = None;
                Saved::Yes
            }
            Err(SaveError::Conflict(conflict)) => {
                note.problem = Some(Problem::Conflict(conflict));
                Saved::No
            }
            Err(SaveError::Vault(error)) => {
                note.problem = Some(Problem::Failed(error.to_string()));
                Saved::No
            }
        }
    }

    pub fn resolve(&mut self, resolution: Resolution, editor: &mut EditorState) {
        let Some(note) = self.note.as_mut() else {
            return;
        };
        match resolution {
            Resolution::LoadFromDisk => match note.session.reload() {
                Ok(text) => {
                    editor.replace_text(&text);
                    note.saved_revision = editor.editor().revision();
                    note.problem = None;
                }
                Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
            },
            Resolution::OverwriteDisk => {
                let revision = editor.editor().revision();
                match note.session.save_overwriting(&editor.editor().text()) {
                    Ok(()) => {
                        note.saved_revision = revision;
                        note.problem = None;
                    }
                    Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
                }
            }
        }
    }

    /// Zpracuje změny na disku: obnoví seznam poznámek a zkontroluje otevřenou poznámku.
    pub fn apply_events(&mut self, events: &[VaultEvent], editor: &mut EditorState) {
        let mut relist = false;
        let mut touched = false;
        for event in events {
            match &event.kind {
                EventKind::Created | EventKind::Removed => relist = true,
                EventKind::Renamed { from } => {
                    relist = true;
                    if let Some(note) = self.note.as_mut()
                        && note.relative() == from
                        && note.session.moved_to(&self.vault, &event.path).is_err()
                    {
                        note.problem =
                            Some(Problem::Failed(format!("Neplatná cesta {}", event.path)));
                    }
                }
                EventKind::Modified => {}
            }
            touched |= self
                .note
                .as_ref()
                .is_some_and(|note| note.relative() == event.path);
        }
        if relist && let Ok(notes) = self.vault.list_notes() {
            self.notes = notes;
        }
        if touched {
            self.check_open_note(editor);
        }
    }

    fn check_open_note(&mut self, editor: &mut EditorState) {
        let dirty = self.is_dirty(editor);
        let Some(note) = self.note.as_mut() else {
            return;
        };
        match note.session.check_external() {
            External::Unchanged => {
                // Disk zase odpovídá tomu, co Samar zná, takže konflikt padl sám.
                if matches!(note.problem, Some(Problem::Conflict(_))) {
                    note.problem = None;
                }
            }
            External::Modified if dirty => {
                note.problem = Some(Problem::Conflict(Conflict::Modified))
            }
            External::Modified => match note.session.reload() {
                Ok(text) => {
                    editor.replace_text(&text);
                    note.saved_revision = editor.editor().revision();
                    note.problem = None;
                }
                Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
            },
            External::Deleted => note.problem = Some(Problem::Conflict(Conflict::Deleted)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use iced::Font;

    use super::*;
    use crate::editor_view::Action;

    fn setup(files: &[(&str, &str)]) -> (tempfile::TempDir, Workspace, EditorState) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let workspace = Workspace::open(dir.path()).unwrap();
        (dir, workspace, EditorState::new("", Font::MONOSPACE, 14.0))
    }

    fn type_text(editor: &mut EditorState, text: &str) {
        editor.apply(Action::Insert(text.into()));
    }

    fn on_disk(workspace: &Workspace, name: &str) -> String {
        fs::read_to_string(workspace.vault().resolve(name).unwrap()).unwrap()
    }

    fn event(kind: EventKind, path: &str) -> VaultEvent {
        VaultEvent {
            kind,
            path: path.into(),
        }
    }

    #[test]
    fn lists_notes_and_opens_one_into_the_editor() {
        let (_dir, mut ws, mut editor) =
            setup(&[("b.md", "bé"), ("Projekty/a.md", "á"), ("x.txt", "")]);
        assert_eq!(ws.notes(), ["b.md", "Projekty/a.md"]);

        ws.open_note("Projekty/a.md", &mut editor).unwrap();
        assert_eq!(editor.editor().text(), "á");
        assert!(!ws.is_dirty(&editor));
        assert_eq!(ws.save(&editor), Saved::Nothing);
    }

    #[test]
    fn edits_make_the_note_dirty_and_save_writes_atomically() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "Příliš žluťoučký kůň");
        assert!(ws.is_dirty(&editor));

        assert_eq!(ws.save(&editor), Saved::Yes);
        assert_eq!(on_disk(&ws, "a.md"), "Příliš žluťoučký kůň");
        assert!(!ws.is_dirty(&editor));
        // Po vlastním zápisu watcher pošle událost a ta nesmí vyvolat konflikt.
        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);
        assert_eq!(ws.note().unwrap().problem(), None);
    }

    #[test]
    fn switching_notes_saves_the_previous_one() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", ""), ("b.md", "druhá")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "rozepsáno");
        ws.open_note("b.md", &mut editor).unwrap();
        assert_eq!(on_disk(&ws, "a.md"), "rozepsáno");
        assert_eq!(editor.editor().text(), "druhá");
    }

    #[test]
    fn external_change_of_clean_note_reloads_it() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        fs::write(ws.vault().resolve("a.md").unwrap(), "z jiného programu").unwrap();

        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);
        assert_eq!(editor.editor().text(), "z jiného programu");
        assert_eq!(ws.note().unwrap().problem(), None);
        assert!(!ws.is_dirty(&editor));
    }

    #[test]
    fn external_change_of_dirty_note_is_a_conflict_and_blocks_saving() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "moje ");
        fs::write(ws.vault().resolve("a.md").unwrap(), "cizí").unwrap();

        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);
        assert_eq!(
            ws.note().unwrap().problem(),
            Some(&Problem::Conflict(Conflict::Modified))
        );
        assert!(!ws.can_autosave());
        assert_eq!(ws.save(&editor), Saved::No);
        assert_eq!(on_disk(&ws, "a.md"), "cizí");
        assert_eq!(editor.editor().text(), "moje 1");

        // Přepnout poznámku se nedá, dokud se konflikt nevyřeší.
        fs::write(ws.vault().resolve("b.md").unwrap(), "b").unwrap();
        assert!(ws.open_note("b.md", &mut editor).is_err());
    }

    #[test]
    fn conflict_resolved_by_loading_from_disk() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "moje ");
        fs::write(ws.vault().resolve("a.md").unwrap(), "cizí").unwrap();
        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);

        ws.resolve(Resolution::LoadFromDisk, &mut editor);
        assert_eq!(editor.editor().text(), "cizí");
        assert_eq!(ws.note().unwrap().problem(), None);
        assert!(!ws.is_dirty(&editor));
        assert!(ws.can_autosave());
    }

    #[test]
    fn conflict_resolved_by_overwriting_disk() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "moje ");
        fs::write(ws.vault().resolve("a.md").unwrap(), "cizí").unwrap();
        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);

        ws.resolve(Resolution::OverwriteDisk, &mut editor);
        assert_eq!(on_disk(&ws, "a.md"), "moje 1");
        assert_eq!(ws.note().unwrap().problem(), None);
        assert!(!ws.is_dirty(&editor));
    }

    #[test]
    fn deleted_note_keeps_text_and_can_be_recreated() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "obsah")]);
        ws.open_note("a.md", &mut editor).unwrap();
        fs::remove_file(ws.vault().resolve("a.md").unwrap()).unwrap();

        ws.apply_events(&[event(EventKind::Removed, "a.md")], &mut editor);
        assert!(ws.notes().is_empty());
        assert_eq!(
            ws.note().unwrap().problem(),
            Some(&Problem::Conflict(Conflict::Deleted))
        );
        assert_eq!(editor.editor().text(), "obsah");

        ws.resolve(Resolution::OverwriteDisk, &mut editor);
        assert_eq!(on_disk(&ws, "a.md"), "obsah");
        // Seznam poznámek se obnoví z události watcheru o znovu vytvořeném souboru.
        ws.apply_events(&[event(EventKind::Created, "a.md")], &mut editor);
        assert_eq!(ws.notes(), ["a.md"]);
        assert_eq!(ws.note().unwrap().problem(), None);
    }

    #[test]
    fn renamed_open_note_keeps_saving_to_the_new_path() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        fs::rename(
            ws.vault().resolve("a.md").unwrap(),
            ws.vault().resolve("Přejmenovaná.md").unwrap(),
        )
        .unwrap();

        ws.apply_events(
            &[event(
                EventKind::Renamed {
                    from: "a.md".into(),
                },
                "Přejmenovaná.md",
            )],
            &mut editor,
        );
        assert_eq!(ws.note().unwrap().relative(), "Přejmenovaná.md");
        assert_eq!(ws.notes(), ["Přejmenovaná.md"]);
        assert_eq!(ws.note().unwrap().problem(), None);

        type_text(&mut editor, "nový ");
        assert_eq!(ws.save(&editor), Saved::Yes);
        assert_eq!(on_disk(&ws, "Přejmenovaná.md"), "nový 1");
        assert!(!ws.vault().resolve("a.md").unwrap().exists());
    }

    #[test]
    fn new_notes_from_other_programs_appear_in_the_list() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "")]);
        fs::write(ws.vault().resolve("nová.md").unwrap(), "x").unwrap();
        ws.apply_events(&[event(EventKind::Created, "nová.md")], &mut editor);
        assert_eq!(ws.notes(), ["a.md", "nová.md"]);
    }

    #[test]
    fn reappearing_file_clears_the_deleted_conflict_when_content_matches() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "obsah")]);
        ws.open_note("a.md", &mut editor).unwrap();
        let path = ws.vault().resolve("a.md").unwrap();
        fs::remove_file(&path).unwrap();
        ws.apply_events(&[event(EventKind::Removed, "a.md")], &mut editor);
        fs::write(&path, "obsah").unwrap();
        ws.apply_events(&[event(EventKind::Created, "a.md")], &mut editor);
        assert_eq!(ws.note().unwrap().problem(), None);
    }

    #[test]
    fn opening_non_markdown_or_outside_paths_fails_with_a_message() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "")]);
        assert!(ws.open_note("../venku.md", &mut editor).is_err());
        assert!(ws.open_note("neexistuje.md", &mut editor).is_err());
        assert!(ws.note().is_none());
    }
}
