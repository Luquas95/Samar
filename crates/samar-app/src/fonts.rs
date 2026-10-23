//! Výběr fontů z tématu: požadovaný font ze systému, jinak systémový monospace.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use fontdb::Database;
use iced::Font;

/// Font z tématu nebo jeho náhrada.
#[derive(Debug, Clone, Copy)]
pub struct Resolved {
    pub font: Font,
    /// `false`, pokud požadovaný font není v systému a použila se náhrada.
    pub found: bool,
}

/// Databáze systémových fontů, načtená jednou při startu.
#[derive(Debug)]
pub struct SystemFonts {
    db: Database,
}

impl SystemFonts {
    pub fn load() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        Self { db }
    }

    pub fn resolve(&self, family: &str) -> Resolved {
        let installed = self.db.faces().any(|face| {
            face.families
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(family))
        });
        if installed {
            Resolved {
                font: Font::with_name(intern(family)),
                found: true,
            }
        } else {
            Resolved {
                font: Font::MONOSPACE,
                found: false,
            }
        }
    }
}

/// `Font::with_name` chce `&'static str`. Názvy z tématu se proto zapamatují a unikají
/// jen jednou za jméno, takže opakované přenačítání tématu paměť neroste.
fn intern(name: &str) -> &'static str {
    static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut names = NAMES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    names
        .entry(name.to_owned())
        .or_insert_with(|| Box::leak(name.to_owned().into_boxed_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_font_falls_back_to_monospace() {
        let fonts = SystemFonts {
            db: Database::new(),
        };
        let resolved = fonts.resolve("JetBrainsMono Nerd Font");
        assert!(!resolved.found);
        assert_eq!(resolved.font, Font::MONOSPACE);
    }

    #[test]
    fn interning_returns_the_same_string() {
        assert!(std::ptr::eq(intern("Foo"), intern("Foo")));
    }
}
