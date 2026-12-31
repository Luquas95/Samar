//! Kam patří úkol, který vznikl mimo poznámky (v kalendářové službě): denní poznámka dne
//! termínu, nebo sběrná poznámka. Chybějící poznámku založí. Sdílené počítačem i Androidem.

use std::collections::BTreeMap;

use jiff::civil::{Date, DateTime};
use samar_core::{Period, PeriodicNotes, Vault};

use crate::{Context, periodic_path, questions, render};

/// Výchozí název sběrné poznámky.
pub const DEFAULT_INBOX: &str = "Přijaté úkoly";

/// Kam jdou úkoly, které vznikly ve službě.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskPlaces {
    /// Denní poznámky, když se do nich úkoly ukládají (volba i modul jsou zapnuté).
    pub daily: Option<PeriodicNotes>,
    /// Text šablony nové denní poznámky (`None` = prázdná poznámka).
    pub template: Option<String>,
    /// Název poznámky pro ostatní úkoly (bez přípony).
    pub inbox: String,
}

/// Název sběrné poznámky z nastavení: jen název v kořeni vaultu, nikdy cesta.
pub fn inbox_name(text: &str) -> String {
    let name = text.trim();
    let name = name.strip_suffix(".md").unwrap_or(name).trim();
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) {
        DEFAULT_INBOX.to_owned()
    } else {
        name.to_owned()
    }
}

/// Šablona denní poznámky, kterou jde použít bez uživatele: šablona s otázkami potřebuje
/// dialog, který běh na pozadí nemá.
pub fn silent_template(text: String) -> Option<String> {
    questions(&text).is_empty().then_some(text)
}

impl TaskPlaces {
    /// Poznámka, do které patří úkol s termínem `due` (`YYYY-MM-DD`), a den, jehož denní
    /// poznámka to je.
    pub fn target(&self, due: Option<&str>) -> (String, Option<Date>) {
        let day = due.and_then(|due| due.parse::<Date>().ok());
        match (&self.daily, day) {
            (Some(notes), Some(day)) => (periodic_path(notes, Period::Day, day), Some(day)),
            _ => (format!("{}.md", inbox_name(&self.inbox)), None),
        }
    }

    /// Cesta poznámky pro úkol; chybějící poznámku založí (denní ze šablony, sběrnou s nadpisem).
    pub fn place(&self, vault: &Vault, due: Option<&str>, now: DateTime) -> Result<String, String> {
        let (path, day) = self.target(due);
        let file = vault.resolve(&path).map_err(|e| e.to_string())?;
        if file.is_file() {
            return Ok(path);
        }
        vault.create_note(&path).map_err(|e| e.to_string())?;
        let text = match (day, &self.template) {
            (Some(day), Some(template)) => {
                let context = Context {
                    path: path.clone(),
                    now: day.to_datetime(now.time()),
                };
                render(template, &context, &BTreeMap::new()).text
            }
            (Some(_), None) => String::new(),
            (None, _) => format!("# {}\n", inbox_name(&self.inbox)),
        };
        if !text.is_empty() {
            std::fs::write(&file, text)
                .map_err(|e| format!("{path}: {}", samar_core::io_message(&e)))?;
        }
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inbox_is_a_name_in_the_vault_root() {
        for (written, name) in [
            ("Schránka", "Schránka"),
            (" Schránka.md ", "Schránka"),
            ("", DEFAULT_INBOX),
            ("../mimo", DEFAULT_INBOX),
            ("složka/poznámka", DEFAULT_INBOX),
            (".samar", DEFAULT_INBOX),
        ] {
            assert_eq!(inbox_name(written), name, "{written:?}");
        }
    }

    #[test]
    fn a_task_without_a_day_or_without_daily_notes_goes_to_the_inbox() {
        let places = TaskPlaces {
            daily: None,
            template: None,
            inbox: "Schránka".to_owned(),
        };
        let inbox = ("Schránka.md".to_owned(), None);
        assert_eq!(places.target(Some("2026-11-12")), inbox);
        assert_eq!(places.target(None), inbox);
        assert_eq!(places.target(Some("nesmysl")), inbox);
    }

    #[test]
    fn a_missing_inbox_is_created_with_a_heading_and_an_existing_one_is_left() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let places = TaskPlaces {
            daily: None,
            template: None,
            inbox: "Schránka".to_owned(),
        };
        let now = "2026-11-12T08:30:00".parse::<DateTime>().unwrap();
        assert_eq!(places.place(&vault, None, now).unwrap(), "Schránka.md");
        let file = dir.path().join("Schránka.md");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Schránka\n");
        std::fs::write(&file, "moje").unwrap();
        assert_eq!(places.place(&vault, None, now).unwrap(), "Schránka.md");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "moje");
    }

    #[test]
    fn a_template_with_questions_is_not_used_in_the_background() {
        assert_eq!(
            silent_template("# Den\n".to_owned()).as_deref(),
            Some("# Den\n")
        );
        assert_eq!(silent_template("{{prompt:Nálada}}".to_owned()), None);
    }
}
