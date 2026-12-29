//! Hledat a nahradit ve vaultu (Ctrl+Shift+H, nebo z fulltextu Ctrl+Shift+F): dialog s dotazem,
//! náhradou a volbami jako v poznámce (`samar_editor::Search`: regulární výraz se skupinami
//! `$1`, velikost písmen, celá slova), náhled s počtem výskytů a poznámek a zápis jako hromadná
//! operace: atomicky, s historií verzí a s „Vrátit poslední hromadnou operaci“ (ADR 0048).

use iced::widget::{Id, button, column, row, text, text_input};
use iced::{Alignment, Element, Task};
use samar_editor::{Search, SearchOptions};

use super::bars::plural;
use super::bulk::BulkAction;
use super::find::Toggle;
use super::{Message, Prompt, Samar};

pub(crate) fn input_id() -> Id {
    Id::new("vault-replace-input")
}

/// Obsah dialogu nahrazení ve vaultu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VaultReplace {
    pub(crate) query: String,
    pub(crate) replacement: String,
    pub(crate) options: SearchOptions,
    /// Chyba v regulárním výrazu, nebo proč náhled nevznikl.
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum VaultReplaceMessage {
    Query(String),
    Replacement(String),
    Toggle(Toggle),
}

impl Samar {
    /// Otevře dialog. `query` předvyplní hledaný text (z fulltextu), jinak se vezme jednořádkový
    /// výběr v editoru.
    pub(super) fn open_vault_replace(&mut self, query: Option<String>) -> Task<Message> {
        if self.workspace.is_none() {
            return Task::none();
        }
        let query = query
            .or_else(|| {
                self.editor
                    .selected_text()
                    .filter(|text| !text.contains('\n'))
            })
            .unwrap_or_default();
        self.overlay = None;
        self.menu = None;
        self.notice = None;
        self.prompt = Some(Prompt::VaultReplace(VaultReplace {
            query,
            ..VaultReplace::default()
        }));
        // Klávesy patří dialogu, ne poznámce pod ním.
        self.editor.set_suspended(true);
        Task::done(Message::Focus(input_id()))
    }

    /// Psaní do polí a přepínače voleb; chyba v regulárním výrazu se ukáže hned.
    pub(super) fn vault_replace_message(&mut self, message: VaultReplaceMessage) {
        let Some(Prompt::VaultReplace(state)) = &mut self.prompt else {
            return;
        };
        match message {
            VaultReplaceMessage::Query(query) => state.query = query,
            VaultReplaceMessage::Replacement(replacement) => state.replacement = replacement,
            VaultReplaceMessage::Toggle(Toggle::Regex) => {
                state.options.regex = !state.options.regex;
            }
            VaultReplaceMessage::Toggle(Toggle::CaseSensitive) => {
                state.options.case_sensitive = !state.options.case_sensitive;
            }
            VaultReplaceMessage::Toggle(Toggle::WholeWord) => {
                state.options.whole_word = !state.options.whole_word;
            }
            VaultReplaceMessage::Toggle(Toggle::InSelection) => {}
        }
        state.error = Search::new(&state.query, state.options)
            .err()
            .map(|error| error.to_string());
    }

    /// Dialog zůstane otevřený s chybou.
    fn keep_vault_replace(&mut self, mut state: VaultReplace, error: String) {
        state.error = Some(error);
        self.prompt = Some(Prompt::VaultReplace(state));
    }

    /// Potvrzení dialogu: rozpracované poznámky obou panelů se uloží, spočítají se výskyty ve
    /// všech poznámkách a ukáže se náhled hromadné operace. Nic se ještě nezapisuje.
    pub(super) fn vault_replace_preview(&mut self, state: VaultReplace) {
        let search = match Search::new(&state.query, state.options) {
            Ok(Some(search)) => search,
            Ok(None) => {
                self.keep_vault_replace(state, "Zadej, co se má hledat.".into());
                return;
            }
            Err(error) => {
                self.keep_vault_replace(state, error.to_string());
                return;
            }
        };
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if let Err(error) = workspace.save_all_before_bulk(&mut self.editor) {
            self.keep_vault_replace(state, error);
            return;
        }
        let mut occurrences = 0;
        let planned = samar_index::plan_edit_notes(workspace.vault(), |_, raw| {
            // Hledá se v textu, jak ho vidí editor; soubor si ponechá BOM a konce řádků.
            let (text, format) = samar_core::TextFormat::decode(raw);
            let (replaced, count) = search.replace_all(&text, &state.replacement);
            occurrences += count;
            (count > 0).then(|| format.encode(&replaced))
        });
        let plan = match planned {
            Ok(plan) => plan,
            Err(error) => {
                self.keep_vault_replace(state, error.to_string());
                return;
            }
        };
        if occurrences == 0 {
            self.keep_vault_replace(state, "Ve vaultu nic nenalezeno.".into());
            return;
        }
        if plan.changes.is_empty() {
            self.keep_vault_replace(state, "Nahrazení by nic nezměnilo.".into());
            return;
        }
        let intro = vec![
            format!(
                "Nahradí se {} v {}.",
                plural(occurrences, "výskyt", "výskyty", "výskytů"),
                plural(plan.changes.len(), "poznámce", "poznámkách", "poznámkách")
            ),
            format!("„{}“ → „{}“", state.query, state.replacement),
        ];
        self.confirm_bulk_with(
            "Nahradit ve vaultu?",
            intro,
            BulkAction::Replace {
                query: state.query,
                occurrences,
            },
            plan,
        );
    }

    /// Obsah dialogu (v okně dotazu uprostřed aplikace).
    pub(crate) fn vault_replace_view<'a>(
        &'a self,
        state: &'a VaultReplace,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;
        let toggle = |label: &'static str, tip: &str, on: bool, toggle: Toggle| {
            let theme = self.theme.clone();
            let message = Message::VaultReplace(VaultReplaceMessage::Toggle(toggle));
            let face = button(text(label).font(font).size(size))
                .padding([2, 6])
                .on_press(message.clone())
                .style(move |_, status| crate::style::flat_button(&theme, on, status));
            self.prompt_stop(self.with_tip(face, tip.to_owned()), message)
        };
        let mut body = column![
            self.label("Hledat a nahradit ve vaultu", colors.muted),
            row![
                text_input("Hledat…", &state.query)
                    .style(crate::style::input(&self.theme))
                    .id(input_id())
                    .font(font)
                    .size(size)
                    .on_input(|query| Message::VaultReplace(VaultReplaceMessage::Query(query)))
                    .on_submit(Message::PromptSubmit),
                toggle(
                    "Aa",
                    "Rozlišovat velikost písmen",
                    state.options.case_sensitive,
                    Toggle::CaseSensitive
                ),
                toggle(
                    "ab",
                    "Jen celá slova",
                    state.options.whole_word,
                    Toggle::WholeWord
                ),
                toggle(".*", "Regulární výraz", state.options.regex, Toggle::Regex),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text_input("Nahradit čím…", &state.replacement)
                .style(crate::style::input(&self.theme))
                .font(font)
                .size(size)
                .on_input(|replacement| {
                    Message::VaultReplace(VaultReplaceMessage::Replacement(replacement))
                })
                .on_submit(Message::PromptSubmit),
        ]
        .spacing(8);
        if state.options.regex {
            body = body.push(self.label(
                "Náhrada smí obsahovat skupiny $1 nebo ${název}.",
                colors.muted,
            ));
        }
        if let Some(error) = &state.error {
            body = body.push(self.label(error.clone(), colors.error));
        }
        body = body.push(self.prompt_buttons([
            (
                "Náhled…",
                "Spočítat výskyty; nic se zatím nezapíše",
                Message::PromptSubmit,
            ),
            crate::view::CANCEL,
        ]));
        body.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, vault_dir};
    use crate::editor_view::Action;

    fn read(dir: &tempfile::TempDir, path: &str) -> String {
        std::fs::read_to_string(dir.path().join(path)).unwrap()
    }

    #[test]
    fn replacing_in_the_vault_previews_writes_keeps_unsaved_text_and_can_be_undone() {
        let dir = vault_dir(&[
            ("a.md", "kočka a Kočka\n"),
            ("P/b.md", "\u{feff}jedna kočka\r\ndruhá\r\n"),
            ("c.md", "pes\n"),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_note("a.md");
        // Neuložená úprava otevřené poznámky se před nahrazením uloží a zůstane.
        let _ = app.update(Message::Editor(Action::Insert("kočka ".into())));

        let _ = app.update(Message::OpenVaultReplace(Some("kočk(a)".into())));
        let _ = app.update(Message::VaultReplace(VaultReplaceMessage::Toggle(
            Toggle::Regex,
        )));
        let _ = app.update(Message::VaultReplace(VaultReplaceMessage::Toggle(
            Toggle::CaseSensitive,
        )));
        let _ = app.update(Message::VaultReplace(VaultReplaceMessage::Replacement(
            "kocour($1)".into(),
        )));
        let _ = app.update(Message::PromptSubmit);
        assert!(
            matches!(&app.prompt, Some(Prompt::ConfirmBulk { lines, .. })
                if lines[0] == "Nahradí se 3 výskyty v 2 poznámkách."),
            "{:?}",
            app.prompt
        );
        // Náhled ještě nic nezapsal, jen uložil rozpracovanou poznámku.
        assert_eq!(read(&dir, "a.md"), "kočka kočka a Kočka\n");
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(read(&dir, "a.md"), "kocour(a) kocour(a) a Kočka\n");
        assert_eq!(read(&dir, "P/b.md"), "\u{feff}jedna kocour(a)\r\ndruhá\r\n");
        assert_eq!(read(&dir, "c.md"), "pes\n");
        // Otevřená poznámka je srovnaná s diskem.
        assert_eq!(app.editor.editor().text(), "kocour(a) kocour(a) a Kočka\n");

        let _ = app.update(Message::UndoBulk);
        assert_eq!(read(&dir, "a.md"), "kočka kočka a Kočka\n");
        assert_eq!(read(&dir, "P/b.md"), "\u{feff}jedna kočka\r\ndruhá\r\n");
        assert_eq!(app.editor.editor().text(), "kočka kočka a Kočka\n");
    }

    #[test]
    fn an_invalid_regex_or_no_match_keeps_the_dialog_open() {
        let dir = vault_dir(&[("a.md", "text\n")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.update(Message::OpenVaultReplace(None));
        let _ = app.update(Message::VaultReplace(VaultReplaceMessage::Toggle(
            Toggle::Regex,
        )));
        let _ = app.update(Message::VaultReplace(VaultReplaceMessage::Query(
            "(".into(),
        )));
        assert!(matches!(
            &app.prompt,
            Some(Prompt::VaultReplace(VaultReplace { error: Some(_), .. }))
        ));
        let _ = app.update(Message::VaultReplace(VaultReplaceMessage::Query(
            "nic".into(),
        )));
        let _ = app.update(Message::PromptSubmit);
        assert!(matches!(
            &app.prompt,
            Some(Prompt::VaultReplace(VaultReplace { error: Some(error), .. }))
                if error == "Ve vaultu nic nenalezeno."
        ));
        assert_eq!(read(&dir, "a.md"), "text\n");
    }
}
