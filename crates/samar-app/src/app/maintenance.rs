//! Údržba poznámek: uložení (Ctrl+S) s Linterem (modul `linter`), obnova z historie verzí
//! (modul `history`) a skládání poznámek (modul `note-composer`): sloučení do jiné poznámky,
//! extrakce výběru do nové a rozdělení poznámky podle nadpisů nebo v místě kurzoru.

use iced::Task;
use samar_md::{LintRules, PropertyValue, SplitAt};

use super::{Message, Prompt, Samar};
use crate::workspace::{Saved, parent_of};

/// Text bez frontmatteru (tělo poznámky).
/// Hláška u úpravy poznámky otevřené ke čtení: co s tím (režim čtení, pravidlo složky).
const READ_ONLY: &str = "Poznámka je otevřená jen ke čtení: přepni nahoře na Live nebo Zdroj.";

fn body_of(text: &str) -> &str {
    // BOM (soubor z Poznámkového bloku) před `---` frontmatter neschová.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return text;
    }
    let mut offset = text.find('\n').map_or(text.len(), |i| i + 1);
    for line in lines {
        offset += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return text[offset..].trim_start_matches(['\n', '\r']);
        }
    }
    text
}

/// Pozice znaku na začátku řádku `line` (počítáno ve znacích).
fn line_start_chars(text: &str, line: usize) -> usize {
    text.split_inclusive('\n')
        .take(line)
        .map(|l| l.chars().count())
        .sum()
}

impl Samar {
    /// Ctrl+S: upraví poznámku Linterem (je-li zapnutý `[linter] on-save`) a hned ji uloží.
    pub(super) fn save_now(&mut self) {
        let on_save = self.module_on(super::modules::LINTER)
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.linter().on_save);
        if on_save {
            self.lint_note();
        }
        if self.save() == Saved::No {
            self.notice =
                Some("Poznámku nejde uložit, vyřeš konflikt s diskem nebo chybu ukládání.".into());
        }
    }

    /// Příkaz „Linter“: jako [`Self::lint_note`], u kresby Excalidraw a nástěnky Kanban řekne,
    /// proč se nic nezměnilo.
    pub(super) fn lint_note_command(&mut self) {
        if self.is_plugin_note() {
            self.notice =
                Some("Linter kresby Excalidraw a nástěnky Kanban nemění (formát pluginu).".into());
            return;
        }
        let has_note = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.note().is_some());
        if !has_note {
            self.notice = Some("Linter: není otevřená žádná poznámka.".into());
            return;
        }
        if !self.editor.is_editable() {
            self.notice = Some(format!("Linter: {READ_ONLY}"));
            return;
        }
        // Zpětná vazba jen u příkazu; linter při uložení mlčí.
        let before = self.editor.editor().text();
        self.lint_note();
        if self.editor.editor().text() == before {
            self.inform("Linter: poznámka odpovídá pravidlům, nic se nezměnilo.");
        } else {
            self.inform("Linter: poznámka upravena (vrátit jde Ctrl+Z).");
        }
    }

    /// Je otevřená poznámka souborem pluginu Obsidianu (kresba `.excalidraw.md`, nebo
    /// `excalidraw-plugin` či `kanban-plugin` ve frontmatteru)? Takovou linter nemění.
    fn is_plugin_note(&self) -> bool {
        let path = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.note())
            .is_some_and(|note| samar_canvas::is_excalidraw_path(note.relative()));
        path || samar_md::is_plugin_data(&self.editor.editor().text())
    }

    /// Upraví otevřenou poznámku pravidly `[linter]` jako jednu úpravu (jde vrátit Ctrl+Z);
    /// kurzor zůstane na svém řádku. Čas úpravy se do frontmatteru zapíše, jen když se poznámka
    /// od uložení změnila.
    pub(super) fn lint_note(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        if workspace.note().is_none() || !self.editor.is_editable() {
            return;
        }
        if self.is_plugin_note() {
            return;
        }
        let settings = workspace.linter();
        let rules = LintRules::from_settings(|key| {
            settings.rule(key).map(|value| match value {
                samar_core::LinterValue::Bool(b) => samar_md::RuleValue::Bool(*b),
                samar_core::LinterValue::Int(n) => samar_md::RuleValue::Int(*n),
                samar_core::LinterValue::Text(t) => samar_md::RuleValue::Text(t.clone()),
            })
        });
        let stamp = crate::clock::now().strftime("%Y-%m-%d %H:%M").to_string();
        let modified = settings
            .modified_property
            .as_deref()
            .filter(|_| workspace.is_dirty(&self.editor))
            .map(|key| (key, stamp.as_str()));
        let text = self.editor.editor().text();
        let linted = samar_md::lint(&text, &rules, modified);
        if linted.text == text {
            return;
        }
        let head = self.editor.editor().selection().head;
        let line = self.editor.cursor_line();
        let column = head.saturating_sub(line_start_chars(&text, line));
        let new_line = linted.map_line(line);
        let line_len = linted
            .text
            .lines()
            .nth(new_line)
            .map_or(0, |l| l.chars().count());
        let at = line_start_chars(&linted.text, new_line) + column.min(line_len);
        // Jen změněný úsek: historie undo nedrží celé kopie dokumentu (#214).
        self.editor.replace_text(&linted.text);
        self.editor.select_range(at..at);
        self.touch_autosave();
    }

    /// Obnoví otevřenou poznámku z verze v historii (jedna úprava, jde vrátit Ctrl+Z).
    pub(super) fn restore_snapshot(&mut self, file: &std::path::Path) {
        let snapshot = samar_core::history::Snapshot {
            time: jiff::civil::DateTime::default(),
            file: file.to_owned(),
        };
        match snapshot.read() {
            Ok(text) if self.editor.is_editable() => {
                let line = self.editor.cursor_line();
                let total = self.editor.editor().text().chars().count();
                self.editor.replace_keeping_selection(0..total, &text);
                let line = line.min(text.lines().count().saturating_sub(1));
                let at = line_start_chars(&text, line);
                self.editor.select_range(at..at);
                self.touch_autosave();
            }
            Ok(_) => self.notice = Some(READ_ONLY.into()),
            Err(error) => self.notice = Some(error),
        }
    }

    /// Sloučí otevřenou poznámku do `target`: tělo připojí na konec cíle, chybějící vlastnosti
    /// doplní, odkazy na ni přesměruje na cíl a ji smaže do koše. Pak otevře cíl.
    pub(super) fn merge_into(&mut self, target: &str) {
        let direct = self.deletes_directly();
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let Some(source) = workspace.note().map(|n| n.relative().to_owned()) else {
            return;
        };
        if source == target {
            return;
        }
        if let Err(error) = workspace.save_before_bulk(&self.editor) {
            self.notice = Some(error);
            return;
        }
        let read = |path: &str| -> Result<String, String> {
            let absolute = workspace.vault().resolve(path).map_err(|e| e.to_string())?;
            std::fs::read_to_string(absolute)
                .map_err(|e| format!("{path}: {}", samar_core::io_message(&e)))
        };
        let (source_text, mut target_text) = match (read(&source), read(target)) {
            (Ok(s), Ok(t)) => (s, t),
            (Err(e), _) | (_, Err(e)) => {
                self.notice = Some(e);
                return;
            }
        };
        let existing: Vec<String> = samar_md::property_entries(&target_text)
            .unwrap_or_default()
            .into_iter()
            .map(|e| e.key)
            .collect();
        for entry in samar_md::property_entries(&source_text).unwrap_or_default() {
            if !existing.contains(&entry.key) {
                let edit = samar_md::set_property(&target_text, &entry.key, &entry.value);
                target_text.replace_range(edit.range, &edit.text);
            }
        }
        // Konce řádků těla podle cíle: poznámka z Windows (CRLF) v cíli s LF (a naopak)
        // nenechá v souboru dva druhy konců řádků.
        let body = body_of(&source_text).trim_end().replace("\r\n", "\n");
        let newline = if target_text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let body = body.replace('\n', newline);
        if !body.is_empty() {
            let trimmed = target_text.trim_end().len();
            target_text.truncate(trimmed);
            if !target_text.is_empty() {
                target_text.push_str(newline);
                target_text.push_str(newline);
            }
            target_text.push_str(&body);
            target_text.push_str(newline);
        }
        let plan = match samar_index::plan_merge(workspace.vault(), &source, target, &target_text) {
            Ok(plan) => plan,
            Err(error) => {
                self.notice = Some(error.to_string());
                return;
            }
        };
        // Co se stane se sloučenou poznámkou, říká volba „Mazání“; obsah je tak jako tak v cíli.
        let fate = if direct {
            format!("„{source}“ se po sloučení smaže přímo, bez koše Samaru.")
        } else {
            format!("„{source}“ se po sloučení přesune do koše.")
        };
        self.confirm_bulk_with(
            &format!("Sloučit „{source}“ do „{target}“?"),
            vec![fate],
            super::bulk::BulkAction::Merge {
                source,
                target: target.to_owned(),
            },
            plan,
        );
    }

    /// Otevře dotaz na název nové poznámky z výběru (předvyplní první nadpis výběru).
    pub(super) fn start_extract(&mut self) -> Task<Message> {
        let Some(note) = self.workspace.as_ref().and_then(|ws| ws.note()) else {
            return Task::none();
        };
        let selected = self.editor.selected_text().unwrap_or_default();
        if selected.trim().is_empty() || !self.editor.is_editable() {
            self.notice =
                Some("Nejdřív vyber text, který se má přesunout do nové poznámky.".into());
            return Task::none();
        }
        let folder = parent_of(note.relative()).to_owned();
        self.prompt_input = selected
            .lines()
            .find(|l| !l.trim().is_empty())
            .filter(|l| l.trim_start().starts_with('#'))
            .map(|l| samar_core::import::sanitize_name(l.trim_start_matches('#')))
            .unwrap_or_default();
        self.prompt = Some(Prompt::Extract { folder });
        self.menu = None;
        // Klávesy patří poli s názvem, ne editoru (Enter by přepsal výběr).
        self.editor.set_suspended(true);
        Task::done(Message::Focus(super::tree::prompt_id()))
    }

    /// Založí poznámku `name` s vybraným textem a výběr nahradí odkazem na ni.
    pub(super) fn extract_selection(&mut self, folder: &str, name: &str) -> Result<(), String> {
        let selected = self
            .editor
            .selected_text()
            .filter(|t| !t.trim().is_empty())
            .ok_or_else(|| "Výběr je prázdný.".to_owned())?;
        let workspace = self.workspace.as_mut().ok_or_else(String::new)?;
        let path = workspace.create_note(folder, name)?;
        let mut content = selected;
        if !content.ends_with('\n') {
            content.push('\n');
        }
        workspace.write_note(&path, &content, &mut self.editor)?;
        let link = workspace.note_link(&path);
        self.insert_text(&link);
        Ok(())
    }
}

impl Samar {
    /// Možnosti rozdělení otevřené poznámky pro výběr v okně: každá úroveň nadpisů, podle které
    /// vznikne aspoň jedna část, a rozdělení v místě kurzoru (je-li co oddělit).
    pub(super) fn split_choices(&self) -> Vec<(String, SplitAt)> {
        let text = self.editor.editor().text();
        let mut choices = Vec::new();
        for level in 1..=6u8 {
            let parts = samar_md::split_parts(&text, SplitAt::Headings(level)).len();
            if parts > 0 {
                choices.push((
                    format!(
                        "Podle nadpisů úrovně {level} ({}): {}",
                        "#".repeat(usize::from(level)),
                        super::bars::plural(parts, "část", "části", "částí")
                    ),
                    SplitAt::Headings(level),
                ));
            }
        }
        let line = SplitAt::Line(self.editor.cursor_line());
        if !samar_md::split_parts(&text, line).is_empty() {
            choices.push(("V místě kurzoru: na dvě poznámky".to_owned(), line));
        }
        choices
    }

    /// Rozdělí otevřenou poznámku (Note composer): části podle `at` přesune do nových poznámek
    /// ve stejné složce (název podle nadpisu části) a v původní je nahradí odkazy. Nejdřív ukáže
    /// náhled s potvrzením; vrátit jde jako ostatní hromadné operace.
    pub(super) fn split_note(&mut self, at: SplitAt) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let Some(source) = workspace.note().map(|n| n.relative().to_owned()) else {
            return;
        };
        if !self.editor.is_editable() {
            self.notice = Some(READ_ONLY.into());
            return;
        }
        if let Err(error) = workspace.save_before_bulk(&self.editor) {
            self.notice = Some(error);
            return;
        }
        let raw = match workspace
            .vault()
            .resolve(&source)
            .map_err(|e| e.to_string())
            .and_then(|p| {
                std::fs::read_to_string(p)
                    .map_err(|e| format!("{source}: {}", samar_core::io_message(&e)))
            }) {
            Ok(raw) => raw,
            Err(error) => {
                self.notice = Some(error);
                return;
            }
        };
        // Části se hledají v textu, jak ho vidí editor; soubory dostanou podobu původního.
        let (text, format) = samar_core::TextFormat::decode(&raw);
        let parts = samar_md::split_parts(&text, at);
        if parts.is_empty() {
            self.notice = Some("Poznámku tady nejde rozdělit, žádná část by nevznikla.".into());
            return;
        }
        let folder = parent_of(&source).to_owned();
        let file = source.rsplit('/').next().unwrap_or(&source);
        let stem = file.strip_suffix(".md").unwrap_or(file);
        let mut created: Vec<(String, String)> = Vec::new();
        let mut links = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let name = part.heading.as_deref().map_or_else(
                || format!("{stem} {}", index + 2),
                samar_core::import::sanitize_name,
            );
            let taken: Vec<String> = created.iter().map(|(path, _)| path.clone()).collect();
            let path = workspace.free_note_path(&folder, &name, &taken);
            links.push(workspace.new_note_link(&path));
            created.push((path, format.encode(&part.content(&text))));
        }
        let after = format.encode(&samar_md::replace_parts(&text, &parts, &links));
        let plan = samar_index::BulkPlan {
            changes: vec![samar_index::FileChange {
                path: source.clone(),
                before: raw,
                after,
            }],
            created,
            ..samar_index::BulkPlan::default()
        };
        self.confirm_bulk(
            &format!("Rozdělit „{source}“?"),
            super::bulk::BulkAction::Split { source },
            plan,
        );
    }
}

/// Hodnota vlastnosti z textu: podle typu stávající hodnoty, jinak odhadem (zaškrtávátko,
/// číslo, datum, text).
pub(crate) fn property_value(existing: Option<&PropertyValue>, input: &str) -> PropertyValue {
    if let Some(value) = existing.and_then(|e| PropertyValue::from_input(e.kind(), input)) {
        return value;
    }
    let input = input.trim();
    if input.eq_ignore_ascii_case("true") || input.eq_ignore_ascii_case("false") {
        PropertyValue::Checkbox(input.eq_ignore_ascii_case("true"))
    } else if !input.is_empty() && input.parse::<f64>().is_ok_and(f64::is_finite) {
        PropertyValue::Number(input.to_owned())
    } else if samar_md::is_date(input) {
        PropertyValue::Date(input.to_owned())
    } else {
        PropertyValue::Text(input.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::palette::OverlayKind;
    use crate::app::tests::{app, vault_dir};

    fn open(files: &[(&str, &str)]) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(files);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        (dir, app)
    }

    #[test]
    fn ctrl_s_lints_when_configured_and_keeps_the_cursor_line() {
        let (dir, mut app) = open(&[
            (
                ".samar/config.toml",
                "[linter]\non-save = true\nlist-marker = \"-\"\nmodified-property = \"upraveno\"\n",
            ),
            ("a.md", "úvod\n# Nadpis\n* bod   \n\n\n\nkonec"),
        ]);
        app.open_note("a.md");
        // Kurzor na řádku „konec“ (6).
        let at = line_start_chars(&app.editor.editor().text(), 6) + 2;
        app.editor.select_range(at..at);
        let _ = app.update(Message::Editor(crate::editor_view::Action::Insert(
            "X".into(),
        )));
        let _ = app.update(Message::SaveNow);
        let text = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
        let stamp = crate::clock::now().strftime("%Y-%m-%d").to_string();
        assert!(
            text.starts_with(&format!("---\nupraveno: {stamp}")),
            "{text}"
        );
        assert!(
            text.ends_with("---\núvod\n\n# Nadpis\n\n- bod\n\nkoXnec\n"),
            "{text}"
        );
        assert_eq!(
            app.editor
                .editor()
                .text()
                .lines()
                .nth(app.editor.cursor_line()),
            Some("koXnec")
        );
        // Bez změny se čas znovu nezapíše a nic se nemění.
        let before = app.editor.editor().text();
        let _ = app.update(Message::SaveNow);
        assert_eq!(app.editor.editor().text(), before);
    }

    #[test]
    fn ctrl_s_without_on_save_only_saves_and_the_command_lints() {
        let (dir, mut app) = open(&[("a.md", "a   \n")]);
        app.open_note("a.md");
        let _ = app.update(Message::Editor(crate::editor_view::Action::Insert(
            "x".into(),
        )));
        let _ = app.update(Message::SaveNow);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "xa   \n"
        );
        let _ = app.update(Message::LintNote);
        assert_eq!(app.editor.editor().text(), "xa\n");
        assert!(app.message().contains("upravena"), "{}", app.message());
        // Podruhé už není co měnit: hláška to řekne, místo aby se nestalo nic.
        let _ = app.update(Message::LintNote);
        assert!(
            app.message().contains("nic se nezměnilo"),
            "{}",
            app.message()
        );
    }

    #[test]
    fn linter_leaves_plugin_files_alone_on_save_and_from_the_command() {
        let drawing = "---\n\nexcalidraw-plugin: parsed\n---\n# Excalidraw Data\n## Text Elements\n\n\n\nText   ^a1\n%%\n## Drawing\n```json\n{}\n```\n%%";
        let (dir, mut app) = open(&[
            (
                ".samar/config.toml",
                "[linter]\non-save = true\nmodified-property = \"upraveno\"\n",
            ),
            ("x.md", drawing),
        ]);
        app.open_note("x.md");
        let at = app.editor.editor().text().chars().count();
        app.editor.select_range(at..at);
        let _ = app.update(Message::Editor(crate::editor_view::Action::Insert(
            "\n".into(),
        )));
        let _ = app.update(Message::SaveNow);
        let saved = std::fs::read_to_string(dir.path().join("x.md")).unwrap();
        assert_eq!(saved, format!("{drawing}\n"));
        let _ = app.update(Message::LintNote);
        assert_eq!(app.editor.editor().text(), format!("{drawing}\n"));
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("Excalidraw"))
        );
    }

    #[test]
    fn saves_are_kept_in_history_and_a_version_can_be_restored() {
        let (dir, mut app) = open(&[("a.md", "původní\n")]);
        app.open_note("a.md");
        let _ = app.update(Message::Editor(crate::editor_view::Action::Insert(
            "nové ".into(),
        )));
        let _ = app.update(Message::SaveNow);
        let versions =
            samar_core::history::snapshots(app.workspace.as_ref().unwrap().vault(), "a.md");
        assert_eq!(versions.len(), 2);
        assert!(dir.path().join(".samar/history/a.md").is_dir());

        let _ = app.update(Message::OpenOverlay(OverlayKind::History));
        assert_eq!(app.overlay_labels().len(), 2);
        // Druhá (starší) verze je původní text.
        let _ = app.update(Message::OverlayMove(1));
        let _ = app.update(Message::OverlayAccept);
        assert_eq!(app.editor.editor().text(), "původní\n");
    }

    #[test]
    fn merging_a_windows_note_drops_its_bom_and_frontmatter_and_keeps_one_line_ending() {
        let (dir, mut app) = open(&[
            (
                "Win.md",
                "\u{feff}---\r\ntags: [w]\r\n---\r\n# Win\r\nřádek\r\n",
            ),
            ("Cíl.md", "Cíl\n"),
        ]);
        app.open_note("Win.md");
        let _ = app.update(Message::OpenOverlay(OverlayKind::MergeTarget));
        let _ = app.update(Message::OverlayInput("Cíl".into()));
        let _ = app.update(Message::OverlayAccept);
        let _ = app.update(Message::PromptSubmit);
        let merged = std::fs::read_to_string(dir.path().join("Cíl.md")).unwrap();
        assert!(
            !merged.contains('\u{feff}') && !merged.contains('\r'),
            "{merged:?}"
        );
        assert!(merged.ends_with("Cíl\n\n# Win\nřádek\n"), "{merged:?}");
        assert_eq!(merged.matches("---").count(), 2, "{merged:?}");
    }

    #[test]
    fn merging_appends_the_body_adds_properties_fixes_links_and_trashes_the_source() {
        let (dir, mut app) = open(&[
            ("Zdroj.md", "---\nstav: nový\nx: 1\n---\n# Zdroj\ntext\n"),
            ("Cíl.md", "---\nx: 2\n---\nCíl\n"),
            ("a.md", "[[Zdroj]] a [[Zdroj#Zdroj|z]]"),
        ]);
        app.open_note("Zdroj.md");
        let _ = app.update(Message::OpenOverlay(OverlayKind::MergeTarget));
        assert_eq!(app.overlay_labels(), ["a", "Cíl"]);
        let _ = app.update(Message::OverlayInput("Cíl".into()));
        let _ = app.update(Message::OverlayAccept);
        // Náhled: nic se ještě nezapsalo.
        assert!(
            matches!(&app.prompt, Some(Prompt::ConfirmBulk { lines, .. })
                if lines.iter().any(|l| l.contains("Cíl.md, a.md"))
                    && lines[0] == "„Zdroj.md“ se po sloučení přesune do koše.")
        );
        assert!(dir.path().join("Zdroj.md").exists());
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Cíl.md")).unwrap(),
            "---\nx: 2\nstav: nový\n---\nCíl\n\n# Zdroj\ntext\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "[[Cíl]] a [[Cíl#Zdroj|z]]"
        );
        assert!(!dir.path().join("Zdroj.md").exists());
        assert_eq!(
            app.workspace.as_ref().unwrap().note().unwrap().relative(),
            "Cíl.md"
        );
        // Vrácení sloučení: cíl, odkazy i smazaný zdroj.
        let _ = app.update(Message::UndoBulk);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Cíl.md")).unwrap(),
            "---\nx: 2\n---\nCíl\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "[[Zdroj]] a [[Zdroj#Zdroj|z]]"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Zdroj.md")).unwrap(),
            "---\nstav: nový\nx: 1\n---\n# Zdroj\ntext\n"
        );
    }

    #[test]
    fn extracting_the_selection_creates_a_note_and_links_it() {
        let (dir, mut app) = open(&[("P/a.md", "úvod\n## Detaily\nobsah\nkonec\n")]);
        app.open_note("P/a.md");
        app.editor.select_range(5..22);
        let _ = app.update(Message::ExtractSelection);
        assert_eq!(app.prompt_input, "Detaily");
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("P/Detaily.md")).unwrap(),
            "## Detaily\nobsah\n"
        );
        assert_eq!(app.editor.editor().text(), "úvod\n[[Detaily]]konec\n");
    }

    #[test]
    fn extracting_with_markdown_links_inserts_a_markdown_link() {
        let (_dir, mut app) = open(&[
            ("P/a.md", "úvod\nobsah\n"),
            (
                ".samar/config.toml",
                "[new-notes]\nlink-format = \"markdown\"\n",
            ),
        ]);
        app.open_note("P/a.md");
        app.editor.select_range(5..10);
        app.extract_selection("P", "Nová věc").unwrap();
        assert_eq!(
            app.editor.editor().text(),
            "úvod\n[Nová věc](P/Nová%20věc.md)\n"
        );
    }

    #[test]
    fn splitting_by_headings_creates_linked_notes_and_can_be_undone() {
        let original = "---\nx: 1\n---\núvod\n## Jedna\nprvní\n\n## Dva\ndruhý\n# Konec\nzávěr\n";
        let (dir, mut app) = open(&[("P/a.md", original), ("P/Jedna.md", "jiná\n")]);
        app.open_note("P/a.md");
        let _ = app.update(Message::OpenOverlay(OverlayKind::SplitNote));
        assert_eq!(
            app.overlay_labels(),
            [
                "Podle nadpisů úrovně 1 (#): 1 část",
                "Podle nadpisů úrovně 2 (##): 2 části",
            ]
        );
        let _ = app.update(Message::OverlayMove(1));
        let _ = app.update(Message::OverlayAccept);
        // Náhled: nic se ještě nezapsalo; obsazený název dostane číslo.
        assert!(
            matches!(&app.prompt, Some(Prompt::ConfirmBulk { lines, .. })
                if lines.iter().any(|l| l == "P/Jedna 2.md, P/Dva.md"))
        );
        assert!(!dir.path().join("P/Dva.md").exists());
        let _ = app.update(Message::PromptSubmit);
        let read = |path: &str| std::fs::read_to_string(dir.path().join(path)).unwrap();
        assert_eq!(read("P/Jedna 2.md"), "## Jedna\nprvní\n");
        assert_eq!(read("P/Dva.md"), "## Dva\ndruhý\n");
        assert_eq!(read("P/Jedna.md"), "jiná\n");
        let split = "---\nx: 1\n---\núvod\n[[Jedna 2]]\n\n[[Dva]]\n# Konec\nzávěr\n";
        assert_eq!(read("P/a.md"), split);
        assert_eq!(app.editor.editor().text(), split);

        // Vrácení smaže nové poznámky a vrátí původní text.
        let _ = app.update(Message::UndoBulk);
        assert_eq!(read("P/a.md"), original);
        assert!(!dir.path().join("P/Jedna 2.md").exists());
        assert!(!dir.path().join("P/Dva.md").exists());
        assert_eq!(app.editor.editor().text(), original);
    }

    #[test]
    fn heading_levels_that_would_split_nothing_are_not_offered() {
        // Jediný nadpis 1. úrovně nese celou poznámku; podle něj by se nic nerozdělilo (#281).
        let (_dir, mut app) = open(&[("a.md", "# Název\n\núvod\n\n## A\na\n\n## B\nb\n")]);
        app.open_note("a.md");
        let _ = app.update(Message::OpenOverlay(OverlayKind::SplitNote));
        assert_eq!(
            app.overlay_labels(),
            ["Podle nadpisů úrovně 2 (##): 2 části"]
        );
    }

    #[test]
    fn splitting_at_the_cursor_names_the_second_half_after_the_note() {
        let (dir, mut app) = open(&[("Plán.md", "první\ndruhá\ntřetí\n")]);
        app.open_note("Plán.md");
        let at = line_start_chars(&app.editor.editor().text(), 1);
        app.editor.select_range(at..at);
        let _ = app.update(Message::OpenOverlay(OverlayKind::SplitNote));
        assert_eq!(app.overlay_labels(), ["V místě kurzoru: na dvě poznámky"]);
        let _ = app.update(Message::OverlayAccept);
        let _ = app.update(Message::PromptSubmit);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Plán 2.md")).unwrap(),
            "druhá\ntřetí\n"
        );
        assert_eq!(app.editor.editor().text(), "první\n[[Plán 2]]\n");
    }

    #[test]
    fn property_values_follow_the_existing_type_or_are_guessed() {
        assert_eq!(property_value(None, "true"), PropertyValue::Checkbox(true));
        assert_eq!(
            property_value(None, "12"),
            PropertyValue::Number("12".into())
        );
        assert_eq!(
            property_value(None, "2026-11-12"),
            PropertyValue::Date("2026-11-12".into())
        );
        assert_eq!(
            property_value(None, "ahoj"),
            PropertyValue::Text("ahoj".into())
        );
        let list = PropertyValue::List(vec!["a".into()]);
        assert_eq!(
            property_value(Some(&list), "x, y"),
            PropertyValue::List(vec!["x".into(), "y".into()])
        );
    }
}
