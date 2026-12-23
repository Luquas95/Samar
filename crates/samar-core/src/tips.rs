//! Texty bublin s popisem (ADR 0056), společné pro počítač a Android.
//!
//! Jedna tabulka: identifikátor ovládacího prvku → český popis. Popis je bez klávesové zkratky;
//! počítač si zkratku připojí sám z mapy kláves podle [`Tip::action`]. Android dostane tytéž texty
//! ve vygenerovaném souboru `android/app/src/main/java/io/github/luquas95/samar/ui/common/Tips.kt`;
//! test `android_tips_match_table` hlídá, že soubor odpovídá tabulce (po změně tabulky ho
//! přegeneruje `SAMAR_UPDATE_TIPS=1 cargo test -p samar-core tips`).
//!
//! V tabulce jsou prvky, které mají protějšek na obou platformách. Texty jen pro jednu platformu
//! zůstávají u místa použití.

/// Text bubliny jednoho ovládacího prvku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tip {
    /// Identifikátor prvku (malá písmena a pomlčky), stejný na obou platformách.
    pub id: &'static str,
    /// Popis v bublině a pro čtečku obrazovky, bez zkratky.
    pub label: &'static str,
    /// Akce v mapě kláves, jejíž zkratku počítač připojí; prázdná = bez zkratky.
    pub action: &'static str,
}

const fn tip(id: &'static str, label: &'static str, action: &'static str) -> Tip {
    Tip { id, label, action }
}

/// Skrytí levého panelu.
pub const PANEL_HIDE: Tip = tip("panel-hide", "Skrýt panel", "toggle-left-panel");
/// Zobrazení skrytého levého panelu.
pub const PANEL_SHOW: Tip = tip("panel-show", "Ukázat panel", "toggle-left-panel");
/// Sekce v řadě ikon panelu.
pub const SECTION_HOME: Tip = tip("section-home", "Domů", "home");
pub const SECTION_SEARCH: Tip = tip("section-search", "Hledat", "search");
pub const SECTION_TASKS: Tip = tip("section-tasks", "Úkoly", "tasks-view");
pub const SECTION_CALENDAR: Tip = tip("section-calendar", "Kalendář", "");
pub const SECTION_GRAPH: Tip = tip("section-graph", "Graf", "graph-view");
pub const SECTION_MODULES: Tip = tip("section-modules", "Moduly", "");
/// Nastavení (dole v panelu).
pub const SETTINGS: Tip = tip("settings", "Nastavení", "settings");
/// Hlavička vaultu v panelu.
pub const NEW_NOTE: Tip = tip("new-note", "Nová poznámka", "new-note");
pub const NEW_FOLDER: Tip = tip("new-folder", "Nová složka", "");
/// Plocha Domů v režimu úprav.
pub const HOME_EDIT_DONE: Tip = tip("home-edit-done", "Ukončit úpravy plochy", "");
pub const HOME_RESET: Tip = tip("home-reset", "Vrátit výchozí rozložení plochy", "");
pub const HOME_WIDGET_REMOVE: Tip = tip("home-widget-remove", "Odebrat widget z plochy", "");
pub const HOME_WIDGET_RESIZE: Tip =
    tip("home-widget-resize", "Změnit velikost (táhněte za roh)", "");
/// Značky kolem výběru (plovoucí lišta na počítači, lišta nad klávesnicí na Androidu).
pub const FORMAT_BOLD: Tip = tip("format-bold", "Tučně", "format-bold");
pub const FORMAT_ITALIC: Tip = tip("format-italic", "Kurzívou", "format-italic");
pub const FORMAT_STRIKE: Tip = tip("format-strike", "Přeškrtnout", "format-strike");
pub const FORMAT_HIGHLIGHT: Tip = tip("format-highlight", "Zvýraznit", "format-highlight");
pub const FORMAT_CODE: Tip = tip("format-code", "Kód", "format-code");
pub const FORMAT_LINK: Tip = tip("format-link", "Odkaz", "format-link");
/// Šipky kalendáře po měsících.
pub const MONTH_PREVIOUS: Tip = tip("month-previous", "Předchozí měsíc", "");
pub const MONTH_NEXT: Tip = tip("month-next", "Další měsíc", "");

/// Všechny texty v pořadí, v jakém se vygenerují pro Android.
pub const ALL: &[Tip] = &[
    PANEL_HIDE,
    PANEL_SHOW,
    SECTION_HOME,
    SECTION_SEARCH,
    SECTION_TASKS,
    SECTION_CALENDAR,
    SECTION_GRAPH,
    SECTION_MODULES,
    SETTINGS,
    NEW_NOTE,
    NEW_FOLDER,
    HOME_EDIT_DONE,
    HOME_RESET,
    HOME_WIDGET_REMOVE,
    HOME_WIDGET_RESIZE,
    FORMAT_BOLD,
    FORMAT_ITALIC,
    FORMAT_STRIKE,
    FORMAT_HIGHLIGHT,
    FORMAT_CODE,
    FORMAT_LINK,
    MONTH_PREVIOUS,
    MONTH_NEXT,
];

/// Text bubliny podle identifikátoru.
pub fn find(id: &str) -> Option<&'static Tip> {
    ALL.iter().find(|tip| tip.id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::PathBuf;

    use super::*;

    /// Cesta k vygenerovanému souboru pro Android.
    fn android_file() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../android/app/src/main/java/io/github/luquas95/samar/ui/common/Tips.kt")
    }

    /// Jméno konstanty v Kotlinu: `panel-hide` → `PANEL_HIDE`.
    fn constant(id: &str) -> String {
        id.replace('-', "_").to_uppercase()
    }

    /// Řetězec v Kotlinu (texty nemají znak `$`, ten se přesto escapuje).
    fn kotlin_string(text: &str) -> String {
        let mut out = String::from("\"");
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '$' => out.push_str("\\$"),
                _ => out.push(c),
            }
        }
        out.push('"');
        out
    }

    /// Zdroj `Tips.kt` z tabulky [`ALL`].
    fn kotlin_source() -> String {
        let mut out = String::new();
        out.push_str(
            "// Vygenerováno z crates/samar-core/src/tips.rs, ručně neupravovat.\n\
             // Přegenerování: SAMAR_UPDATE_TIPS=1 cargo test -p samar-core tips\n\
             package io.github.luquas95.samar.ui.common\n\
             \n\
             /**\n \
             * Texty bublin společné s počítačem (ADR 0056): popis ovládacího prvku bez zkratky.\n \
             * Stejný text dostane čtečka obrazovky (`contentDescription`).\n \
             */\n\
             object Tips {\n",
        );
        for tip in ALL {
            out.push_str(&format!(
                "    const val {} = {}\n",
                constant(tip.id),
                kotlin_string(tip.label)
            ));
        }
        out.push_str(
            "\n    /** Identifikátor prvku → popis (stejné identifikátory jako na počítači). */\n",
        );
        out.push_str("    val ALL: Map<String, String> =\n        linkedMapOf(\n");
        for tip in ALL {
            out.push_str(&format!(
                "            {} to {},\n",
                kotlin_string(tip.id),
                constant(tip.id)
            ));
        }
        out.push_str("        )\n}\n");
        out
    }

    #[test]
    fn ids_are_unique_and_well_formed() {
        let mut seen = HashSet::new();
        for tip in ALL {
            assert!(seen.insert(tip.id), "identifikátor {} je dvakrát", tip.id);
            assert!(
                tip.id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "identifikátor {} má jen malá písmena, číslice a pomlčky",
                tip.id
            );
            assert!(!tip.label.trim().is_empty(), "{} nemá popis", tip.id);
            // Zkratku si připojuje počítač; v textu nesmí být.
            assert!(
                !tip.label.contains("Ctrl+"),
                "{} má v popisu zkratku",
                tip.id
            );
        }
    }

    #[test]
    fn find_returns_the_entry() {
        assert_eq!(find("panel-hide"), Some(&PANEL_HIDE));
        assert_eq!(find("není"), None);
    }

    #[test]
    fn android_tips_match_table() {
        let expected = kotlin_source();
        let path = android_file();
        if std::env::var_os("SAMAR_UPDATE_TIPS").is_some() {
            std::fs::write(&path, &expected).unwrap();
        }
        let actual = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            actual, expected,
            "Tips.kt pro Android neodpovídá tabulce; přegenerujte: SAMAR_UPDATE_TIPS=1 cargo test -p samar-core tips"
        );
    }
}
