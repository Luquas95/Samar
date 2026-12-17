//! Akce nad stromem souborů: kontextové menu, dotazy (název, smazání, styl) a přesun tažením.

use iced::Task;
use iced::widget::Id;

use super::{MenuItem, Message, Prompt, Samar};
use crate::workspace::parent_of;

/// Ikony nabízené v dialogu „Ikona a barva“ (běžné znaky, které má každé písmo).
pub(crate) const ICONS: &[&str] = &["★", "●", "◆", "■", "♥", "✎", "⚑", "☰", "☀", "✔"];

/// Barvy nabízené v dialogu „Ikona a barva“ (zeleň motivu AMOLED a pár doplňkových).
pub(crate) const COLORS: &[(u8, u8, u8)] = &[
    (0x00, 0xaa, 0x00),
    (0xe5, 0xc0, 0x7b),
    (0xe0, 0x6c, 0x75),
    (0x61, 0xaf, 0xef),
    (0xc6, 0x78, 0xdd),
    (0x56, 0xb6, 0xc2),
    (0xd1, 0x9a, 0x66),
    (0xff, 0xff, 0xff),
];

/// Identifikátor textového pole dotazu, aby šlo do něj hned psát.
pub(crate) fn prompt_id() -> Id {
    Id::new("tree-prompt")
}

impl Samar {
    pub(super) fn is_dir(&self, path: &str) -> bool {
        path.is_empty()
            || self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.rows().iter().any(|row| row.path == path && row.is_dir))
    }

    /// Složka, ve které se má založit nová položka „u“ `path`.
    pub(super) fn folder_of(&self, path: &str) -> String {
        if self.is_dir(path) {
            path.to_owned()
        } else {
            parent_of(path).to_owned()
        }
    }

    pub(super) fn toggle_dir(&mut self, path: &str) {
        if let Some(workspace) = &mut self.workspace {
            workspace.toggle_dir(path);
        }
    }

    pub(super) fn menu_pick(&mut self, item: MenuItem, path: String) -> Task<Message> {
        self.menu = None;
        self.notice = None;
        self.prompt_input.clear();
        let prompt = match item {
            MenuItem::OpenInNewTab => {
                self.open_note_in_new_tab(&path);
                return Task::none();
            }
            MenuItem::ToggleBookmark => {
                self.toggle_bookmark(&path);
                return Task::none();
            }
            MenuItem::FolderNote => {
                let Some(workspace) = &mut self.workspace else {
                    return Task::none();
                };
                match workspace.create_folder_note(&path) {
                    Ok(note) => self.open_note(&note),
                    Err(error) => self.notice = Some(error),
                }
                return Task::none();
            }
            MenuItem::NewNote => Prompt::NewNote {
                parent: self.folder_of(&path),
            },
            MenuItem::NewFolder => Prompt::NewFolder {
                parent: self.folder_of(&path),
            },
            MenuItem::Rename => {
                let name = path.rsplit('/').next().unwrap_or(&path);
                self.prompt_input = name.strip_suffix(".md").unwrap_or(name).to_owned();
                Prompt::Rename { path }
            }
            MenuItem::Trash => {
                let unlisted = self
                    .workspace
                    .as_ref()
                    .filter(|_| self.is_dir(&path))
                    .and_then(|ws| ws.vault().resolve(&path).ok())
                    .map_or(0, |dir| samar_core::attachments::unlisted_files(&dir));
                Prompt::ConfirmTrash { path, unlisted }
            }
            MenuItem::Duplicate => {
                let Some(workspace) = &mut self.workspace else {
                    return Task::none();
                };
                match workspace.duplicate(&path) {
                    Ok(copy) if copy.to_lowercase().ends_with(".md") => self.open_note(&copy),
                    Ok(_) => {}
                    Err(error) => self.notice = Some(error),
                }
                return Task::none();
            }
            MenuItem::MoveTo => {
                self.moving = Some(path);
                return self.update(Message::OpenOverlay(
                    super::palette::OverlayKind::MoveTarget,
                ));
            }
            MenuItem::CopyPath => {
                self.notice = Some(format!("Cesta zkopírována: {path}"));
                return iced::clipboard::write(path);
            }
            MenuItem::ShowInFileManager => {
                if let Some(workspace) = &self.workspace {
                    let folder = self.folder_of(&path);
                    let dir = workspace.vault().root().join(folder);
                    if let Err(error) = crate::system::open_in_file_manager(&dir) {
                        self.notice = Some(error);
                    }
                }
                return Task::none();
            }
            MenuItem::Style => Prompt::Style { path },
        };
        let text_prompt = matches!(
            prompt,
            Prompt::NewNote { .. }
                | Prompt::NewFolder { .. }
                | Prompt::Rename { .. }
                | Prompt::Extract { .. }
        );
        self.open_prompt(prompt, text_prompt)
    }

    /// Nová poznámka (`new_note`) nebo složka z lišty, palety nebo zkratky: do složky podle
    /// `[new-notes]`, ne podle místa ve stromu.
    pub(super) fn new_entry(&mut self, note: bool) -> Task<Message> {
        let Some(workspace) = &self.workspace else {
            return Task::none();
        };
        let parent = workspace.new_entry_parent();
        self.menu = None;
        self.notice = None;
        self.prompt_input.clear();
        let prompt = if note {
            Prompt::NewNote { parent }
        } else {
            Prompt::NewFolder { parent }
        };
        self.open_prompt(prompt, true)
    }

    fn open_prompt(&mut self, prompt: Prompt, text_prompt: bool) -> Task<Message> {
        self.prompt = Some(prompt);
        // Dialog je uprostřed okna nad editorem: klávesy patří jemu, ne poznámce pod ním.
        self.editor.set_suspended(true);
        if text_prompt {
            Task::done(Message::Focus(prompt_id()))
        } else {
            Task::none()
        }
    }

    pub(super) fn prompt_submit(&mut self) -> Task<Message> {
        let Some(prompt) = self.prompt.take() else {
            return Task::none();
        };
        let name = std::mem::take(&mut self.prompt_input);
        if matches!(prompt, Prompt::ConfirmClose) {
            return iced::exit();
        }
        if let Prompt::Rescue { path, .. } = &prompt {
            self.restore_rescue(path);
            return Task::none();
        }
        if let Prompt::ConfirmSync { first, deletes, .. } = prompt {
            self.editor.request_focus();
            self.sync_confirm(first, deletes);
            return Task::none();
        }
        if let Prompt::Extract { folder } = &prompt {
            match self.extract_selection(folder, &name) {
                Ok(()) => {
                    self.notice = None;
                    self.editor.request_focus();
                }
                Err(error) => {
                    self.notice = Some(error);
                    self.prompt_input = name;
                    self.prompt = Some(prompt);
                }
            }
            return Task::none();
        }
        if let Prompt::ConfirmBulk { action, plan, .. } = prompt {
            self.run_bulk(action, plan);
            self.editor.request_focus();
            return Task::none();
        }
        if let Prompt::ConfirmModuleOff { id, .. } = prompt {
            self.confirm_module_off(id);
            if self.settings.is_none() {
                self.editor.request_focus();
            }
            return Task::none();
        }
        if let Prompt::VaultReplace(state) = prompt {
            self.vault_replace_preview(state);
            return Task::none();
        }
        if let Prompt::Rename { path } = &prompt {
            match crate::workspace::Workspace::rename_target(path, &name) {
                Ok(target) => match self.relocate_or_confirm(path, &target, false) {
                    Ok(()) => {
                        if !matches!(self.prompt, Some(Prompt::ConfirmBulk { .. })) {
                            self.editor.request_focus();
                        }
                    }
                    Err(error) => {
                        self.notice = Some(error);
                        self.prompt_input = name;
                        self.prompt = Some(prompt);
                    }
                },
                Err(error) => {
                    self.notice = Some(error);
                    self.prompt_input = name;
                    self.prompt = Some(prompt);
                }
            }
            return Task::none();
        }
        let Some(workspace) = &mut self.workspace else {
            return Task::none();
        };
        // `Ok(Some(cesta))` otevře poznámku, `Err` nechá dotaz otevřený pro opravu.
        let result: Result<Option<String>, String> = match &prompt {
            Prompt::NewNote { parent } => workspace.create_note(parent, &name).map(Some),
            Prompt::NewFolder { parent } => workspace.create_folder(parent, &name).map(|_| None),
            Prompt::ConfirmTrash { path, .. } => {
                workspace.trash_entry(path, &mut self.editor).map(|()| None)
            }
            Prompt::Style { .. }
            | Prompt::Extract { .. }
            | Prompt::ConfirmSync { .. }
            | Prompt::Rename { .. }
            | Prompt::ConfirmBulk { .. }
            | Prompt::ConfirmModuleOff { .. }
            | Prompt::VaultReplace(_)
            | Prompt::ConfirmClose
            | Prompt::Rescue { .. } => Ok(None),
        };
        self.settle_autosave();
        match result {
            Ok(open) => {
                self.notice = None;
                self.editor.request_focus();
                if let Some(path) = open {
                    self.open_note(&path);
                    // Nová poznámka dostane šablonu podle složky.
                    if matches!(prompt, Prompt::NewNote { .. }) {
                        return self.apply_folder_template(&path);
                    }
                }
            }
            Err(error) => {
                self.notice = Some(error);
                self.prompt_input = name;
                self.prompt = Some(prompt);
            }
        }
        Task::none()
    }

    pub(super) fn set_style(
        &mut self,
        path: &str,
        icon: Option<Option<String>>,
        color: Option<Option<String>>,
    ) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let mut result = Ok(());
        if let Some(icon) = icon {
            result = workspace.set_icon(path, icon.as_deref());
        }
        if let Some(color) = color {
            result = result.and_then(|()| workspace.set_color(path, color.as_deref()));
        }
        self.notice = result.err();
    }

    pub(super) fn drag_start(&mut self, path: String) {
        self.menu = None;
        self.drag = Some(path);
    }

    /// Uvolnění tlačítka: na stejném řádku je to klik, na jiném přesun do složky pod ukazatelem.
    pub(super) fn pointer_released(&mut self) {
        let Some(source) = self.drag.take() else {
            return;
        };
        let Some(target) = self.hover.clone() else {
            return;
        };
        if target == source {
            if self.is_dir(&source) {
                self.toggle_dir(&source);
                // Složka s poznámkou (Folder Note) ji klikem otevře.
                if let Some(note) = self
                    .workspace
                    .as_ref()
                    .filter(|_| self.module_on(super::modules::FOLDER_NOTES))
                    .and_then(|workspace| workspace.folder_note(&source))
                {
                    self.open_note(&note);
                }
            } else {
                self.open_note(&source);
            }
            return;
        }
        let dir = self.folder_of(&target);
        if dir == parent_of(&source) {
            return;
        }
        let target = crate::workspace::Workspace::move_target(&source, &dir);
        if let Err(error) = self.relocate_or_confirm(&source, &target, true) {
            self.notice = Some(error);
        }
        self.settle_autosave();
    }

    /// „Přesunout do…“: přesune `source` do složky `dir` (`""` = kořen).
    pub(super) fn move_to(&mut self, source: &str, dir: &str) {
        let target = crate::workspace::Workspace::move_target(source, dir);
        if let Err(error) = self.relocate_or_confirm(source, &target, true) {
            self.notice = Some(error);
        }
        self.settle_autosave();
    }
}
