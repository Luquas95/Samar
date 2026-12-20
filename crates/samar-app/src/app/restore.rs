//! Obnova práce po restartu (UX-01): spuštění bez argumentu otevře poslední vault a v něm taby
//! a rozdělení editoru z minula. Řídí to globální volba `start.restore-last-vault` (výchozí
//! zapnuto). Rozložení se ukládá do stavu okna (`samar_core::UiState`, `ui-state.toml`) pod
//! cestou vaultu, kdykoli se změní; vault, který už neexistuje, se přeskočí a ukáže se uvítání.

use std::path::Path;

use iced::Task;
use samar_core::settings::{Kind, Setting, Value, lookup, read_table};

use super::{Message, Samar, modules};
use crate::editor_view::EditorState;
use crate::style;

/// Klíč volby v globálním `config.toml`.
pub(crate) const RESTORE_KEY: &str = "start.restore-last-vault";

pub(crate) fn restore_setting() -> Setting {
    Setting {
        key: RESTORE_KEY,
        section: "general",
        label: "Obnovit poslední vault",
        description: "Při spuštění bez argumentu se otevře naposledy otevřený vault a v něm taby a rozdělení editoru z minula. Vault, který už neexistuje, se přeskočí a ukáže se uvítání. Platí jen v globálním nastavení.",
        kind: Kind::Bool,
        default: Value::Bool(true),
    }
}

impl Samar {
    /// Je obnova zapnutá? Čte se jen z globálního nastavení (při startu ještě žádný vault není).
    pub(super) fn restore_enabled(&self) -> bool {
        let setting = restore_setting();
        let value = self
            .global_config
            .as_deref()
            .and_then(|path| read_table(path).ok())
            .and_then(|table| lookup(&table, RESTORE_KEY).and_then(|v| setting.parse(v).ok()));
        value.unwrap_or(setting.default) == Value::Bool(true)
    }

    /// Start bez argumentu: otevře poslední existující vault, je-li obnova zapnutá.
    pub(super) fn open_last_vault(&mut self) -> Task<Message> {
        if !self.restore_enabled() {
            return Task::none();
        }
        // `retain_existing` už vyřadil smazané vaulty; první v seznamu je poslední otevřený.
        let Some(last) = self.recent.paths().first().cloned() else {
            return Task::none();
        };
        if !last.is_dir() {
            return Task::none();
        }
        self.open_vault(&last)
    }

    /// Prázdný editor pro nový panel se stejnými volbami jako aktivní editor.
    pub(super) fn fresh_editor(&self) -> EditorState {
        let mut fresh = EditorState::new("", self.editor_font.font, self.editor_size());
        fresh.set_folding(self.module_on(modules::FOLDING));
        fresh.set_wheel_zoom(self.module_on(modules::ZOOM));
        fresh.set_tables(self.module_on(modules::TABLES));
        fresh.set_wrap(self.editor.wraps());
        fresh.set_syntax(Some(style::syntax_colors(&self.theme, &self.formatting)));
        fresh.set_mode(self.editor_mode);
        fresh.set_images(self.images.clone());
        fresh.set_preview_delay(self.link_preview);
        fresh.set_tasks(self.editor.tasks().clone());
        fresh
    }

    /// Po otevření vaultu obnoví jeho uložené taby a rozdělení (je-li obnova zapnutá).
    pub(super) fn restore_layout(&mut self) {
        let Some(path) = self.ui_state_path.clone() else {
            return;
        };
        let Some(key) = self.layout_key() else {
            return;
        };
        if !self.restore_enabled() {
            return;
        }
        let state = samar_core::UiState::load(&path);
        let Some(layout) = state.layouts.get(&key) else {
            return;
        };
        let fresh = self.fresh_editor();
        if let Some(workspace) = &mut self.workspace
            && let Err(error) = workspace.restore_layout(layout, fresh, &mut self.editor)
        {
            self.notice = Some(error);
        }
        self.saved_layout = self.workspace.as_ref().map(|ws| ws.layout());
        self.request_embeds();
        self.refresh_panel();
    }

    /// Klíč rozložení v `ui-state.toml`: cesta kořene vaultu.
    fn layout_key(&self) -> Option<String> {
        let root = self.workspace.as_ref()?.vault().root();
        Some(root.to_string_lossy().into_owned())
    }

    /// Uloží rozložení tabů, když se od posledního uložení změnilo (volá se po každé zprávě).
    pub(super) fn persist_layout(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let layout = workspace.layout();
        if self.saved_layout.as_ref() == Some(&layout) {
            return;
        }
        let (Some(path), Some(key)) = (self.ui_state_path.clone(), self.layout_key()) else {
            return;
        };
        let mut state = samar_core::UiState::load(&path);
        state.layouts.insert(key, layout.clone());
        // Rozložení zmizelých vaultů se zapomenou.
        state.layouts.retain(|vault, _| Path::new(vault).is_dir());
        // Stav okna je jen pohodlí: nepovedené uložení se nehlásí při každé změně tabu.
        let _ = state.save(&path);
        self.saved_layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::vault_dir;

    fn app_with_state(dir: &Path) -> Samar {
        let mut app = crate::app::tests::app();
        app.ui_state_path = Some(dir.join("state").join("ui-state.toml"));
        app.global_config = Some(dir.join("config").join("config.toml"));
        app
    }

    #[test]
    fn tabs_and_split_survive_a_restart_and_missing_files_are_skipped() {
        let vault = vault_dir(&[("a.md", "A"), ("b.md", "B"), ("c.md", "C")]);
        let state = tempfile::tempdir().unwrap();

        let mut app = app_with_state(state.path());
        let _ = app.update(Message::OpenVault(vault.path().to_owned()));
        let _ = app.update(Message::OpenNote("a.md".into()));
        let _ = app.update(Message::OpenInNewTab("b.md".into()));
        let _ = app.update(Message::Split(crate::workspace::SplitDirection::Right));
        let _ = app.update(Message::OpenNote("c.md".into()));
        let saved = app.workspace.as_ref().unwrap().layout();
        assert_eq!(saved.tabs, ["a.md", "b.md"]);
        assert_eq!(saved.second_tabs, ["c.md"]);
        assert!(saved.focus_second);

        // Restart: stejný stav okna, poslední vault z nedávných.
        let mut again = app_with_state(state.path());
        again.recent.add(vault.path());
        let _ = again.open_last_vault();
        let ws = again.workspace.as_ref().unwrap();
        assert_eq!(ws.layout(), saved);
        assert_eq!(ws.note().unwrap().relative(), "c.md");

        // Smazaný soubor se vynechá, zbytek zůstane.
        std::fs::remove_file(vault.path().join("b.md")).unwrap();
        let mut third = app_with_state(state.path());
        third.recent.add(vault.path());
        let _ = third.open_last_vault();
        let ws = third.workspace.as_ref().unwrap();
        assert_eq!(ws.layout().tabs, ["a.md"]);
        assert_eq!(ws.layout().second_tabs, ["c.md"]);
    }

    #[test]
    fn restore_can_be_switched_off_and_a_vanished_vault_shows_the_welcome() {
        let state = tempfile::tempdir().unwrap();
        let vault = vault_dir(&[("a.md", "A")]);

        let mut app = app_with_state(state.path());
        app.recent.add(vault.path());
        let config = state.path().join("config").join("config.toml");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "[start]\nrestore-last-vault = false\n").unwrap();
        let _ = app.open_last_vault();
        assert!(app.workspace.is_none());

        std::fs::remove_file(&config).unwrap();
        let mut gone = app_with_state(state.path());
        gone.recent.add(&state.path().join("zmizelý"));
        let _ = gone.open_last_vault();
        assert!(gone.workspace.is_none());
    }
}
