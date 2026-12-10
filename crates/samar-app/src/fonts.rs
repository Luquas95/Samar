//! Výběr fontů z tématu: vestavěný Liberation Sans, jinak font ze systému, jinak Liberation Sans.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use fontdb::Database;
use iced::Font;
use iced::advanced::graphics::text::font_system;

/// Výchozí font, který je součástí aplikace (Liberation Sans, licence SIL OFL).
pub const DEFAULT_FAMILY: &str = "Liberation Sans";

/// Vestavěné řezy Liberation Sans; licence je v `assets/fonts/LICENSE-Liberation.txt`.
pub const BUNDLED: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../assets/fonts/LiberationSans-Bold.ttf"),
    include_bytes!("../assets/fonts/LiberationSans-Italic.ttf"),
    include_bytes!("../assets/fonts/LiberationSans-BoldItalic.ttf"),
];

/// Složka systémových písem Androidu (Roboto, Noto včetně symbolů a emoji).
#[cfg(target_os = "android")]
const ANDROID_FONTS: &str = "/system/fonts";

pub fn default_font() -> Font {
    Font::with_name(DEFAULT_FAMILY)
}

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
    /// Načte systémové fonty a zaregistruje vestavěné (opakované volání nic nezdvojí).
    pub fn load() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        let mut system = font_system().write().expect("zámek písem je otrávený");
        for bytes in BUNDLED {
            system.load_font(Cow::Borrowed(bytes));
        }
        // Na Androidu `load_system_fonts` nic nenajde a cosmic-text nemá záložní seznam, takže
        // znaky mimo Liberation Sans (šipky, emoji úkolů) by byly prázdné obdélníky (#121).
        // Písma ze systému se jen namapují, nenačítají se celá do paměti.
        #[cfg(target_os = "android")]
        {
            db.load_fonts_dir(ANDROID_FONTS);
            system.raw().db_mut().load_fonts_dir(ANDROID_FONTS);
        }
        Self { db }
    }

    pub fn resolve(&self, family: &str) -> Resolved {
        if family.eq_ignore_ascii_case(DEFAULT_FAMILY) {
            return Resolved {
                font: default_font(),
                found: true,
            };
        }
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
                font: default_font(),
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
    fn unknown_font_falls_back_to_bundled_default() {
        let fonts = SystemFonts {
            db: Database::new(),
        };
        let resolved = fonts.resolve("Neexistující Font");
        assert!(!resolved.found);
        assert_eq!(resolved.font, default_font());
    }

    #[test]
    fn bundled_default_is_always_found() {
        let fonts = SystemFonts {
            db: Database::new(),
        };
        let resolved = fonts.resolve("liberation sans");
        assert!(resolved.found);
        assert_eq!(resolved.font, default_font());
    }

    #[test]
    fn bundled_fonts_are_valid_and_named_liberation_sans() {
        let mut db = Database::new();
        for bytes in BUNDLED {
            db.load_font_data(bytes.to_vec());
        }
        assert_eq!(db.faces().count(), BUNDLED.len());
        assert!(
            db.faces()
                .all(|face| face.families.iter().any(|(name, _)| name == DEFAULT_FAMILY))
        );
    }

    #[test]
    fn interning_returns_the_same_string() {
        assert!(std::ptr::eq(intern("Foo"), intern("Foo")));
    }
}
