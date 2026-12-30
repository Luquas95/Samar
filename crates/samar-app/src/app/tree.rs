//! Akce nad stromem souborů: kontextové menu, dotazy (název, smazání, styl) a přesun tažením.

use iced::Task;
use iced::widget::Id;

use super::keyring::PlainAnswer;
use super::{MenuItem, Message, Prompt, Samar};
use crate::editor_view::{Action, KeyEdit, Shortcut, key_edit};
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

/// O kolik řádků posune výběr PageUp a PageDown.
const PAGE_ROWS: isize = 10;

/// Identifikátor textového pole dotazu, aby šlo do něj hned psát.
pub(crate) fn prompt_id() -> Id {
    Id::new("tree-prompt")
}

/// Identifikátor posuvné části stromu (odrolování k řádku s fokusem).
pub(crate) fn tree_scroll_id() -> Id {
    Id::new("tree-scroll")
}

/// Je ve složce víc než jedna položka? Smazání takové složky se potvrzuje i do koše. Nečitelná
/// složka se počítá jako plná.
fn holds_more(dir: &std::path::Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    let first: Vec<_> = entries.take(2).collect();
    match first.as_slice() {
        [] => false,
        [Ok(only)] => {
            only.file_type().is_ok_and(|kind| kind.is_dir())
                && std::fs::read_dir(only.path()).map_or(true, |mut inner| inner.next().is_some())
        }
        _ => true,
    }
}

/// Odroluje strom o co nejméně, aby byl vidět řádek `index` z `count` stejně vysokých řádků.
struct RevealRow {
    index: usize,
    count: usize,
}

impl RevealRow {
    /// Nové odrolování, nebo `None`, když je řádek vidět celý.
    fn offset(&self, view: f32, content: f32, offset: f32) -> Option<f32> {
        let row = content / self.count.max(1) as f32;
        let top = row * self.index as f32;
        if top < offset {
            Some(top)
        } else if top + row > offset + view {
            Some((top + row - view).max(0.0))
        } else {
            None
        }
    }
}

impl<T> iced::advanced::widget::Operation<T> for RevealRow {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        translation: iced::Vector,
        state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if id != Some(&tree_scroll_id()) {
            return;
        }
        if let Some(y) = self.offset(bounds.height, content_bounds.height, translation.y) {
            state.scroll_to(iced::widget::operation::AbsoluteOffset {
                x: None,
                y: Some(y),
            });
        }
    }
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
                let dir = self
                    .workspace
                    .as_ref()
                    .filter(|_| self.is_dir(&path))
                    .and_then(|ws| ws.vault().resolve(&path).ok());
                let unlisted = dir
                    .as_deref()
                    .map_or(0, samar_core::attachments::unlisted_files);
                let ask = self.deletes_directly()
                    || unlisted > 0
                    || dir.as_deref().is_some_and(holds_more);
                if !ask {
                    return self.trash_now(path);
                }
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
                return self.update(Message::CopyPath(path));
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

    /// Přesune položku do koše bez dotazu: vrátit ji jde z hlášky nebo Ctrl+Z ve stromu.
    fn trash_now(&mut self, path: String) -> Task<Message> {
        self.prompt = Some(Prompt::ConfirmTrash { path, unlisted: 0 });
        let task = self.prompt_submit();
        // Neúspěch vrací dotaz s chybou; tady žádný dialog nebyl, chyba patří do řádku dole.
        if self
            .prompt
            .take_if(|prompt| matches!(prompt, Prompt::ConfirmTrash { .. }))
            .is_some()
        {
            self.notice = self.prompt_error.take();
        }
        task
    }

    /// Je poznámka `path` (`None` = otevřená) v záložkách?
    pub(crate) fn note_bookmarked(&self, path: Option<&str>) -> bool {
        self.workspace.as_ref().is_some_and(|ws| {
            path.or_else(|| ws.note().map(|note| note.relative()))
                .is_some_and(|path| ws.bookmarks().iter().any(|marked| marked == path))
        })
    }

    /// Po změně otevřené poznámky (přepínač, odkaz, nová poznámka…) odroluje strom tak, aby
    /// její řádek byl vidět. Viditelný řádek stromem nehne; rodiče rozbalilo samo otevření.
    pub(super) fn reveal_in_tree(&mut self) -> Option<Task<Message>> {
        let workspace = self.workspace.as_ref()?;
        let path = workspace.note()?.relative();
        if self.tree_snap.as_deref() == Some(path) {
            return None;
        }
        self.tree_snap = Some(path.to_owned());
        let rows = workspace.rows();
        let index = rows.iter().position(|row| row.path == path)?;
        Some(iced::advanced::widget::operate(RevealRow {
            index,
            count: rows.len(),
        }))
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

    /// Založí poznámku `name` ve složce pro nové poznámky a otevře ji v novém tabu (rychlý
    /// přepínač, UX-19); dostane šablonu podle složky.
    pub(super) fn create_note_named(&mut self, name: &str) -> Task<Message> {
        let Some(workspace) = &mut self.workspace else {
            return Task::none();
        };
        let parent = workspace.new_entry_parent();
        match workspace.create_note(&parent, name) {
            Ok(path) => {
                self.open_note_in_new_tab(&path);
                self.apply_folder_template(&path)
            }
            Err(error) => {
                self.notice = Some(error);
                Task::none()
            }
        }
    }

    fn open_prompt(&mut self, prompt: Prompt, text_prompt: bool) -> Task<Message> {
        // Přejmenování nabídne celý dosavadní název vybraný: psaní ho nahradí (UX-47).
        let rename = matches!(prompt, Prompt::Rename { .. });
        self.prompt = Some(prompt);
        // Dialog je uprostřed okna nad editorem: klávesy patří jemu, ne poznámce pod ním.
        self.editor.set_suspended(true);
        if text_prompt && rename {
            // Fokus a výběr jako jedna řada operací: kdyby výběr doběhl před fokusem,
            // fokus by kurzor posunul na konec a výběr zrušil.
            iced::widget::operation::focus(prompt_id())
                .chain(iced::widget::operation::select_all(prompt_id()))
        } else if text_prompt {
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
            self.keyring.exiting = true;
            return self.exit();
        }
        if let Prompt::ConfirmPurge(what) = &prompt {
            self.purge_confirmed(what);
            self.editor.request_focus();
            return Task::none();
        }
        if let Prompt::Rescue { path, .. } = &prompt {
            self.restore_rescue(path);
            return Task::none();
        }
        if let Prompt::ConfirmForgetVault { path } = &prompt {
            self.confirm_forget(path);
            return Task::none();
        }
        if let Prompt::ConfirmDisconnect { path } = &prompt {
            self.confirm_disconnect(path);
            return Task::none();
        }
        if let Prompt::ConfirmDeleteOption { key } = prompt {
            self.delete_secret_option(key);
            return Task::none();
        }
        if let Prompt::ConfirmResetList { key } = prompt {
            self.reset_list(key);
            return self.settings_effects();
        }
        if let Prompt::ApproveExtension(request) = &prompt {
            self.approve_confirmed(request);
            return self.settings_effects();
        }
        if let Prompt::PlainPassword { path, .. } = &prompt {
            self.save_consented(path, true);
            return self.settings_effects();
        }
        if let Prompt::PlainOption { key, .. } = prompt {
            self.answer_secret_option(key, PlainAnswer::Plain);
            return self.settings_effects();
        }
        if let Prompt::UnsavedSettings { what, next } = prompt {
            return self.save_unsaved(what, next);
        }
        if let Prompt::ConfirmSync { first, deletes, .. } = prompt {
            // Synchronizaci jde spustit i z Nastavení, klávesy pak patří jemu.
            if self.settings.is_none() {
                self.editor.request_focus();
            }
            self.sync_confirm(first, deletes);
            return Task::none();
        }
        if let Prompt::ConfirmTasks { first, deletes, .. } = prompt {
            if self.settings.is_none() {
                self.editor.request_focus();
            }
            self.caldav_confirm(first, deletes);
            return Task::none();
        }
        if let Prompt::ConfirmDisconnectCalendar { path } = &prompt {
            self.confirm_calendar_disconnect(path);
            return Task::none();
        }
        if let Prompt::Extract { folder } = &prompt {
            match self.extract_selection(folder, &name) {
                Ok(()) => {
                    self.notice = None;
                    self.editor.request_focus();
                }
                Err(error) => {
                    self.prompt_error = Some(error);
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
        if let Prompt::ConfirmModuleOff { id, scope, .. } = prompt {
            match scope {
                super::settings::Scope::Vault => self.confirm_module_off(id),
                scope => self.confirm_shown_module_off(id, &scope),
            }
            if self.settings.is_none() {
                self.editor.request_focus();
            }
            return Task::none();
        }
        if let Prompt::VaultReplace(state) = prompt {
            self.vault_replace_preview(state);
            return Task::none();
        }
        // Řádek mazané položky: kurzor stromu pak přejde na položku, která se na něj posune.
        let trashed_row = match &prompt {
            Prompt::ConfirmTrash { path, .. } => self
                .workspace
                .as_ref()
                .and_then(|ws| ws.rows().iter().position(|row| row.path == *path)),
            _ => None,
        };
        if let Prompt::Rename { path } = &prompt {
            match crate::workspace::Workspace::rename_target(path, &name) {
                Ok(target) => match self.relocate_or_confirm(path, &target, false) {
                    Ok(()) => {
                        if self.tree_focus {
                            // Přejmenování ze stromu (F2): klávesnice zůstane stromu.
                            self.tree_cursor = Some(target);
                        } else if !matches!(self.prompt, Some(Prompt::ConfirmBulk { .. })) {
                            self.editor.request_focus();
                        }
                    }
                    Err(error) => {
                        self.prompt_error = Some(error);
                        self.prompt_input = name;
                        self.prompt = Some(prompt);
                    }
                },
                Err(error) => {
                    self.prompt_error = Some(error);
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
            | Prompt::ConfirmTasks { .. }
            | Prompt::ConfirmDisconnectCalendar { .. }
            | Prompt::Rename { .. }
            | Prompt::ConfirmBulk { .. }
            | Prompt::ConfirmModuleOff { .. }
            | Prompt::VaultReplace(_)
            | Prompt::ConfirmClose
            | Prompt::Rescue { .. }
            | Prompt::ConfirmForgetVault { .. }
            | Prompt::ConfirmDisconnect { .. }
            | Prompt::PlainPassword { .. }
            | Prompt::PlainOption { .. }
            | Prompt::ConfirmDeleteOption { .. }
            | Prompt::ConfirmResetList { .. }
            | Prompt::ApproveExtension(_)
            | Prompt::ConfirmPurge(_)
            | Prompt::UnsavedSettings { .. } => Ok(None),
        };
        self.settle_autosave();
        match result {
            Ok(open) => {
                self.notice = None;
                // Smazání potvrdí hláška s cestou k obnovení (UX-17).
                if let Prompt::ConfirmTrash { path, .. } = &prompt {
                    self.inform_trashed(path);
                }
                // Smazání ze stromu nechá klávesnici stromu (Ctrl+Z, šipky).
                let from_tree = self.tree_focus && matches!(prompt, Prompt::ConfirmTrash { .. });
                if from_tree {
                    // Smazání mohlo vyměnit stav editoru (zavřený tab): klávesnice zůstane stromu.
                    self.editor.set_suspended(true);
                    if let (Some(row), Some(ws)) = (trashed_row, &self.workspace) {
                        let rows = ws.rows();
                        let next = row.min(rows.len().saturating_sub(1));
                        self.tree_cursor = rows.get(next).map(|r| r.path.clone());
                    }
                } else {
                    self.editor.request_focus();
                }
                if let Some(path) = open {
                    // Nová poznámka dostane vlastní tab, rozepsaná zůstane otevřená (UX-18);
                    // domovský tab se jen nahradí.
                    let home = self
                        .workspace
                        .as_ref()
                        .and_then(|ws| ws.tabs().active_path())
                        .is_none_or(|active| active == crate::workspace::HOME);
                    if home {
                        self.open_note(&path);
                    } else {
                        self.open_note_in_new_tab(&path);
                    }
                    // Nová poznámka dostane šablonu podle složky.
                    if matches!(prompt, Prompt::NewNote { .. }) {
                        return self.apply_folder_template(&path);
                    }
                }
            }
            Err(error) => {
                self.prompt_error = Some(error);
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
        self.prompt_error = result.err();
    }

    pub(super) fn drag_start(&mut self, path: String) {
        self.menu = None;
        // Klik do stromu mu dá klávesnici: šipky, Enter, F2 a Delete patří stromu (UX-04).
        // Psaní a úpravy textu si klávesnici vezmou zpět do editoru (`typed`, `tree_edit`).
        self.focus_tree(Some(path.clone()));
        self.drag = Some(path);
    }

    /// Přesune klávesnici do stromu na řádek `path` (`None` = aktivní poznámka nebo první řádek).
    pub(super) fn focus_tree(&mut self, path: Option<String>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let rows = workspace.rows();
        let path = path
            .or_else(|| workspace.note().map(|note| note.relative().to_owned()))
            .filter(|path| rows.iter().any(|row| &row.path == path))
            .or_else(|| rows.first().map(|row| row.path.clone()));
        self.tree_cursor = path;
        self.tree_focus = true;
        self.panel_cursor = None;
        self.editor.set_suspended(true);
    }

    /// Po obnovení z koše (UX-62): rámeček fokusu stromu přejde podle cesty na obnovenou
    /// položku, nebo na nejbližší viditelnou nadřazenou složku, když je sbalená.
    pub(super) fn tree_cursor_to_restored(&mut self, path: &str) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let rows = workspace.rows();
        let mut candidate = path;
        loop {
            if rows.iter().any(|row| row.path == candidate) {
                self.tree_cursor = Some(candidate.to_owned());
                return;
            }
            let parent = parent_of(candidate);
            if parent.is_empty() || parent == candidate {
                return;
            }
            candidate = parent;
        }
    }

    /// Má strom klávesnici? Jen dokud ji nevzal editor (klik do něj) ani nic nad ním.
    pub(crate) fn tree_has_focus(&self) -> bool {
        self.tree_focus
            && self.tree_cursor.is_some()
            && self.editor.is_suspended()
            && self.prompt.is_none()
            && self.overlay.is_none()
            && self.menu.is_none()
            && self.editor_menu.is_none()
            && self.settings.is_none()
            && self.task_dialog.is_none()
            && self.template_dialog.is_none()
            && self.meta_edit.is_none()
            && self.importer.is_none()
            && self.script_input.is_none()
    }

    /// Klávesa ve stromu (UX-04): šipky posouvají výběr, vlevo a vpravo sbalí a rozbalí
    /// složku, Enter otevře poznámku (a předá klávesnici editoru) nebo přepne složku, F2
    /// přejmenuje, Delete smaže do koše, Escape vrátí klávesnici editoru. `None` = klávesa
    /// stromu nepatří.
    pub(super) fn tree_key(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Option<Task<Message>> {
        use iced::keyboard::Key;
        use iced::keyboard::key::Named;
        if !self.tree_has_focus() || modifiers.alt() {
            return None;
        }
        // Ctrl+Z ve stromu vrátí právě smazanou položku (UX-17).
        if modifiers.command() {
            let undo = self.info.as_ref().and_then(|info| info.undo_trash.clone());
            return match (key.as_ref(), undo) {
                (Key::Character("z" | "Z"), Some(path)) if !modifiers.shift() => {
                    self.undo_trash(&path);
                    Some(Task::none())
                }
                _ => None,
            };
        }
        let Key::Named(named) = key else {
            return None;
        };
        let cursor = self.tree_cursor.clone()?;
        let rows: Vec<(String, bool, usize)> = self
            .workspace
            .as_ref()?
            .rows()
            .iter()
            .map(|row| (row.path.clone(), row.is_dir, row.depth))
            .collect();
        let at = rows.iter().position(|(path, ..)| *path == cursor);
        let is_dir = at.is_some_and(|i| rows[i].1);
        let expanded = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.is_expanded(&cursor));
        let step = |delta: isize| -> Option<String> {
            let next = match at {
                Some(i) => i
                    .saturating_add_signed(delta)
                    .min(rows.len().saturating_sub(1)),
                None => 0,
            };
            rows.get(next).map(|(path, ..)| path.clone())
        };
        let delta = match named {
            Named::ArrowUp => Some(-1),
            Named::ArrowDown => Some(1),
            Named::Home => Some(-isize::MAX),
            Named::End => Some(isize::MAX),
            Named::PageUp => Some(-PAGE_ROWS),
            Named::PageDown => Some(PAGE_ROWS),
            Named::ArrowRight if is_dir && expanded => Some(1),
            _ => None,
        };
        if let Some(delta) = delta {
            let Some(path) = step(delta) else {
                return Some(Task::none());
            };
            // Strom se odroluje k řádku s fokusem (UX-04). Poměrná poloha řádku v seznamu
            // drží řádek vždy ve viditelné části, ať je strom jakkoli vysoký.
            let index = rows.iter().position(|(p, ..)| *p == path).unwrap_or(0);
            let fraction = index as f32 / rows.len().saturating_sub(1).max(1) as f32;
            self.tree_cursor = Some(path);
            return Some(iced::widget::operation::snap_to(
                tree_scroll_id(),
                iced::widget::operation::RelativeOffset {
                    x: None,
                    y: Some(fraction),
                },
            ));
        }
        match named {
            Named::ArrowRight if is_dir => self.toggle_dir(&cursor),
            Named::ArrowLeft if is_dir && expanded => self.toggle_dir(&cursor),
            Named::ArrowLeft => {
                // Na nadřazenou složku.
                let parent = parent_of(&cursor);
                if !parent.is_empty() {
                    self.tree_cursor = Some(parent.to_owned());
                }
            }
            Named::Enter | Named::Space if is_dir => {
                self.toggle_dir(&cursor);
                if let Some(note) = self
                    .workspace
                    .as_ref()
                    .filter(|_| self.module_on(super::modules::FOLDER_NOTES))
                    .and_then(|workspace| workspace.folder_note(&cursor))
                {
                    self.open_note(&note);
                    self.focus_tree(Some(cursor));
                }
            }
            Named::Enter => {
                self.tree_focus = false;
                if modifiers.shift() {
                    self.open_note_in_new_tab(&cursor);
                } else {
                    self.open_note(&cursor);
                }
                self.editor.request_focus();
            }
            Named::F2 => return Some(self.menu_pick(MenuItem::Rename, cursor)),
            Named::Delete => return Some(self.menu_pick(MenuItem::Trash, cursor)),
            // Esc i Tab vrátí klávesnici editoru (Shift+F6 ji dá dál pravému panelu).
            Named::Escape | Named::Tab => {
                self.tree_focus = false;
                self.editor.request_focus();
            }
            _ => return None,
        }
        Some(Task::none())
    }

    /// Je v okně text, do kterého jde psát?
    pub(super) fn text_takes_keys(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|ws| ws.note().is_some())
            && !self.text_hidden()
            && self.editor.is_editable()
    }

    /// Napsaný text, který nevzal žádný prvek okna: ze stromu přejde klávesnice do editoru
    /// a text se v něm napíše. Další znaky z téhož okamžiku přijdou, až když ji editor má.
    pub(super) fn typed(&mut self, text: &str) -> Task<Message> {
        if self.overlay_open()
            || self.settings.is_some()
            || !self.text_takes_keys()
            || (self.editor.is_suspended() && !self.tree_has_focus())
        {
            return Task::none();
        }
        self.focus_active_editor();
        self.update(Message::Editor(crate::editor_view::typed(text)))
    }

    /// Klávesa, která ve stromu nic neznamená, ale v textu ano (Backspace, Ctrl+V, Ctrl+Z…):
    /// klávesnice přejde do editoru a úprava se v něm provede.
    pub(super) fn tree_edit(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Task<Message> {
        if modifiers.alt() || !self.tree_has_focus() || !self.text_takes_keys() {
            return Task::none();
        }
        let selected = self.editor.selected_text();
        let action = match key_edit(key, modifiers) {
            None
            | Some(KeyEdit::Action(
                Action::Move(..) | Action::Newline | Action::Indent | Action::Outdent,
            )) => return Task::none(),
            Some(KeyEdit::Action(action)) => action,
            // Kopírování text nemění, klávesnice zůstane stromu.
            Some(KeyEdit::Clipboard(Shortcut::Copy)) => {
                return selected.map_or_else(Task::none, iced::clipboard::write);
            }
            Some(KeyEdit::Clipboard(Shortcut::Cut)) => {
                let Some(selected) = selected else {
                    return Task::none();
                };
                self.focus_active_editor();
                let cut = self.update(Message::Editor(Action::DeleteSelection));
                return Task::batch([iced::clipboard::write(selected), cut]);
            }
            Some(KeyEdit::Clipboard(Shortcut::Paste)) => {
                self.focus_active_editor();
                return iced::clipboard::read()
                    .map(|text| Message::Editor(text.map_or(Action::PasteImage, Action::Paste)));
            }
            Some(KeyEdit::Clipboard(Shortcut::PastePlain)) => {
                self.focus_active_editor();
                return iced::clipboard::read().map(|text| {
                    text.map_or(Message::Noop, |text| Message::Editor(Action::Insert(text)))
                });
            }
        };
        self.focus_active_editor();
        self.update(Message::Editor(action))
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
                // Klik na složku nechá klávesnici stromu (šipky pak pokračují od ní).
                self.focus_tree(Some(source));
            } else {
                // Klik myší na poznámku ji otevře a klávesnici nechá stromu: šipky, F2 a Delete
                // platí pro řádek, na který uživatel klikl. Editoru ji dá Enter, dvojklik nebo
                // klik do textu.
                self.open_note(&source);
                self.focus_tree(Some(source));
                // Prst klávesy stromu nemá, dotykem se otevírá rovnou k psaní.
                if self.touch_ui() {
                    self.tree_focus = false;
                    self.editor.request_focus();
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};

    #[test]
    fn the_tree_scrolls_only_as_far_as_the_active_row_needs() {
        let row = |index| RevealRow { index, count: 100 };
        // 100 řádků po 20 bodech, okno 200 bodů odrolované na 400.
        assert_eq!(row(22).offset(200.0, 2000.0, 400.0), None);
        assert_eq!(row(5).offset(200.0, 2000.0, 400.0), Some(100.0));
        assert_eq!(row(50).offset(200.0, 2000.0, 400.0), Some(820.0));
        assert_eq!(row(0).offset(200.0, 2000.0, 0.0), None);
    }

    #[test]
    fn opening_or_creating_a_note_reveals_it_in_the_tree() {
        let dir = vault_dir(&[("a.md", "A"), ("x/y/b.md", "B")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let shown = |app: &Samar, path: &str| {
            app.workspace
                .as_ref()
                .is_some_and(|ws| ws.rows().iter().any(|row| row.path == path))
        };
        assert!(!shown(&app, "x/y/b.md"));
        let _ = app.update(Message::OpenNote("x/y/b.md".into()));
        assert!(shown(&app, "x/y/b.md"));
        assert_eq!(app.tree_snap.as_deref(), Some("x/y/b.md"));
        // Podruhé už strom nehýbe, uživatel ho mohl odrolovat jinam.
        assert!(app.reveal_in_tree().is_none());
        let _ = app.update(Message::MenuPick(MenuItem::NewNote, "x".into()));
        let _ = app.update(Message::PromptInput("Nová".into()));
        let _ = app.update(Message::PromptSubmit);
        assert!(shown(&app, "x/Nová.md"));
        assert_eq!(app.tree_snap.as_deref(), Some("x/Nová.md"));
    }
}
