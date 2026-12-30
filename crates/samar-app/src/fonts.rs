//! Výběr fontů z tématu: vestavěný Figtree (a Liberation Sans), jinak font ze systému, jinak
//! Figtree.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use iced::Font;
use iced::advanced::graphics::text::cosmic_text::fontdb::Source;
use iced::advanced::graphics::text::font_system;

/// Výchozí font, který je součástí aplikace (Figtree, licence SIL OFL 1.1, ADR 0057).
pub const DEFAULT_FAMILY: &str = samar_theme::DEFAULT_FONT;

/// Dřívější výchozí font, zůstává přibalený pro starší `theme.toml` a pro znaky, které
/// Figtree nemá.
pub const FALLBACK_FAMILY: &str = "Liberation Sans";

/// Vestavěné řezy Figtree (licence v `assets/fonts/LICENSE-Figtree.txt`) a Liberation Sans
/// (`assets/fonts/LICENSE-Liberation.txt`).
pub const BUNDLED: [&[u8]; 10] = [
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Italic.ttf"),
    include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
    include_bytes!("../assets/fonts/Figtree-BoldItalic.ttf"),
    include_bytes!("../assets/fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../assets/fonts/LiberationSans-Bold.ttf"),
    include_bytes!("../assets/fonts/LiberationSans-Italic.ttf"),
    include_bytes!("../assets/fonts/LiberationSans-BoldItalic.ttf"),
];

/// Počet řezů Figtree na začátku [`BUNDLED`].
#[cfg(test)]
const FIGTREE_FACES: usize = 6;
/// Složka systémových písem Androidu (Roboto, Noto včetně symbolů a emoji).
#[cfg(target_os = "android")]
const ANDROID_FONTS: &str = "/system/fonts";

/// Soubory písem v `/system/fonts`, které se mají načíst.
#[cfg(target_os = "android")]
fn android_font_files() -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(ANDROID_FONTS) else {
        return Vec::new();
    };
    let names: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    names
        .iter()
        .filter(|name| !skip_android_font(name, &names))
        .map(|name| std::path::Path::new(ANDROID_FONTS).join(name))
        .collect()
}

/// Vynechat písmo? `NotoColorEmoji.ttf` je od Androidu 13 ve formátu COLRv1, který vykreslování
/// textu neumí (emoji zůstanou prázdná). `NotoColorEmojiLegacy.ttf` má stejný název rodiny
/// s bitmapami CBDT, proto se při jeho přítomnosti použije jen ono.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn skip_android_font(name: &str, all: &[String]) -> bool {
    name == "NotoColorEmoji.ttf" && all.iter().any(|other| other == "NotoColorEmojiLegacy.ttf")
}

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

/// Názvy rodin písem, které jsou k dispozici (malými písmeny), zjištěné jednou při startu.
///
/// Systémová písma načítá cosmic-text do své databáze sám (`FontSystem::new`); druhá databáze
/// jen kvůli `resolve` by znovu prošla všechny soubory písem a držela jejich popis v paměti
/// dvakrát (#272). Stačí množina názvů rodin.
#[derive(Debug)]
pub struct SystemFonts {
    families: HashSet<String>,
}

impl SystemFonts {
    /// Zaregistruje vestavěné fonty (opakované volání nic nezdvojí) a zapamatuje si názvy rodin.
    pub fn load() -> Self {
        // Otrávený zámek (panika jinde při práci s písmy) aplikaci neshodí, pokračuje se s daty.
        let mut system = font_system()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let db = system.raw().db_mut();
        // Vestavěné řezy se odkazují přímo na data v binárce. `FontSystem::load_font` z Icedu by
        // je zkopíroval na haldu (`Cow::into_owned`, 2 MB), takže se přidají do databáze
        // cosmic-textu přímo, a to jen jednou. Načítají se při startu, než se cokoli vysází.
        let loaded = db.faces().any(|face| {
            face.families
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(DEFAULT_FAMILY))
                && matches!(face.source, Source::Binary(_))
        });
        if !loaded {
            for bytes in BUNDLED {
                let _ = db.load_font_source(Source::Binary(Arc::new(bytes)));
            }
        }
        // Na Androidu `load_system_fonts` nic nenajde a cosmic-text nemá záložní seznam, takže
        // znaky mimo vestavěná písma (šipky, emoji úkolů) by byly prázdné obdélníky (#121).
        // Písma ze systému se jen namapují, nenačítají se celá do paměti.
        #[cfg(target_os = "android")]
        for path in android_font_files() {
            let _ = db.load_font_file(&path);
        }
        let families = db
            .faces()
            .flat_map(|face| face.families.iter().map(|(name, _)| name.to_lowercase()))
            .collect();
        Self { families }
    }

    pub fn resolve(&self, family: &str) -> Resolved {
        if family.eq_ignore_ascii_case(DEFAULT_FAMILY) {
            return Resolved {
                font: default_font(),
                found: true,
            };
        }
        if family.eq_ignore_ascii_case(FALLBACK_FAMILY) {
            return Resolved {
                font: Font::with_name(FALLBACK_FAMILY),
                found: true,
            };
        }
        if self.families.contains(&family.to_lowercase()) {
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

/// Názvy rodin písem, která jdou použít, tak jak se jmenují. Prochází celou databázi, volat na
/// pozadí.
pub fn family_names() -> Vec<String> {
    let mut system = font_system()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let faces = system.raw().db().faces();
    // První název rodiny je anglický, další jsou překlady téhož.
    let mut names: Vec<String> = faces
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .filter(|name| name != "Iced-Icons")
        .collect();
    names.sort_unstable();
    names.dedup();
    names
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
    use iced::advanced::graphics::text::cosmic_text::fontdb::Database;

    #[test]
    fn colrv1_emoji_font_is_skipped_when_bitmap_version_exists() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let android13 = names(&[
            "Roboto-Regular.ttf",
            "NotoColorEmoji.ttf",
            "NotoColorEmojiLegacy.ttf",
        ]);
        assert!(skip_android_font("NotoColorEmoji.ttf", &android13));
        assert!(!skip_android_font("NotoColorEmojiLegacy.ttf", &android13));
        assert!(!skip_android_font("Roboto-Regular.ttf", &android13));
        // Starší Android má jen bitmapové NotoColorEmoji.ttf, to zůstane.
        let android12 = names(&["Roboto-Regular.ttf", "NotoColorEmoji.ttf"]);
        assert!(!skip_android_font("NotoColorEmoji.ttf", &android12));
    }

    #[test]
    fn unknown_font_falls_back_to_bundled_default() {
        let fonts = SystemFonts {
            families: HashSet::new(),
        };
        let resolved = fonts.resolve("Neexistující Font");
        assert!(!resolved.found);
        assert_eq!(resolved.font, default_font());
    }

    #[test]
    fn bundled_fonts_are_always_found() {
        let fonts = SystemFonts {
            families: HashSet::new(),
        };
        let resolved = fonts.resolve("figtree");
        assert!(resolved.found);
        assert_eq!(resolved.font, default_font());
        let older = fonts.resolve("liberation sans");
        assert!(older.found);
        assert_eq!(older.font, Font::with_name(FALLBACK_FAMILY));
    }

    #[test]
    fn bundled_fonts_are_registered_once_and_families_resolve() {
        let fonts = SystemFonts::load();
        let _ = SystemFonts::load();
        assert!(fonts.resolve("Liberation Sans").found);
        assert!(fonts.resolve("Figtree").found);
        // Rodina z databáze cosmic-textu (písmo ikon Icedu), bez ohledu na velikost písmen.
        assert!(fonts.resolve("ICED-ICONS").found);
        assert!(!fonts.resolve("Neexistující Font").found);
        let mut system = font_system()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bundled = system
            .raw()
            .db()
            .faces()
            .filter(|face| {
                matches!(face.source, Source::Binary(_))
                    && face
                        .families
                        .iter()
                        .any(|(name, _)| name == DEFAULT_FAMILY || name == FALLBACK_FAMILY)
            })
            .count();
        assert_eq!(bundled, BUNDLED.len());
    }

    #[test]
    fn bundled_fonts_are_valid_and_named_figtree_and_liberation_sans() {
        let mut db = Database::new();
        for bytes in BUNDLED {
            db.load_font_data(bytes.to_vec());
        }
        assert_eq!(db.faces().count(), BUNDLED.len());
        let named = |family: &str| {
            db.faces()
                .filter(|face| face.families.iter().any(|(name, _)| name == family))
                .count()
        };
        assert_eq!(named(DEFAULT_FAMILY), FIGTREE_FACES);
        assert_eq!(named(FALLBACK_FAMILY), BUNDLED.len() - FIGTREE_FACES);
    }

    #[test]
    fn interning_returns_the_same_string() {
        assert!(std::ptr::eq(intern("Foo"), intern("Foo")));
    }
}
