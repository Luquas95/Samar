//! Skin tématu (issue #303, doplněk ADR 0057): volitelná sada ikon sekcí a volitelné
//! ilustrace. Obojí jsou jen data: názvy ikon a souborů pro každé místo v rozhraní. Kde se
//! ikona nebo obrázek kreslí, rozhoduje aplikace; téma říká jen co.
//!
//! Názvy (`[skin]` v `theme.toml`, hodnoty sad, místa) jsou stejné na počítači i na Androidu.

use serde::Deserialize;

/// Sada ikon sekcí (`[skin] icons`). Ostatní ikony rozhraní jsou vždy Lucide.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconSet {
    /// Lucide jako všude jinde (výchozí).
    #[default]
    Lucide,
    /// Vesmírné ikony ze sady Phosphor (MIT), téma UFO.
    Space,
}

/// Místo v rozhraní, které může mít ikonu ze sady tématu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionIcon {
    Home,
    Search,
    Tasks,
    Calendar,
    Graph,
    Modules,
    /// Připnuté položky v levém panelu.
    Pinned,
    Settings,
}

impl SectionIcon {
    /// Všechna místa v pevném pořadí.
    pub const ALL: [Self; 8] = [
        Self::Home,
        Self::Search,
        Self::Tasks,
        Self::Calendar,
        Self::Graph,
        Self::Modules,
        Self::Pinned,
        Self::Settings,
    ];
}

impl IconSet {
    /// Název ikony Phosphor (soubor `<název>.svg`, řez regular) pro místo `icon`; `None`
    /// znamená ikonu Lucide.
    pub fn phosphor(self, icon: SectionIcon) -> Option<&'static str> {
        match self {
            Self::Lucide => None,
            Self::Space => Some(match icon {
                SectionIcon::Home => "planet",
                SectionIcon::Search => "binoculars",
                SectionIcon::Tasks => "rocket-launch",
                SectionIcon::Calendar => "moon-stars",
                SectionIcon::Graph => "atom",
                SectionIcon::Modules => "flying-saucer",
                SectionIcon::Pinned => "sparkle",
                SectionIcon::Settings => "gear-six",
            }),
        }
    }
}

/// Sada ilustrací (`[skin] illustrations`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Illustrations {
    /// Bez ilustrací (výchozí).
    #[default]
    None,
    /// Kreslené ilustrace tématu UFO.
    Ufo,
}

/// Místo pro ilustraci. Ilustrace je jen tam, kde není obsah: nikdy pod textem poznámky
/// a nikdy neubírá místo obsahu, když se nevejde, není vidět.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtSlot {
    /// Levý panel dole nad košem, jen když je pod stromem volné místo.
    PanelBottom,
    /// Domovský tab: obzor planety dole.
    HomeHorizon,
    /// Domovský tab: malý obrázek vedle nadpisu.
    HomeBadge,
    /// Pravý panel pod obsahem.
    SidePanel,
    /// Domovský tab bez obsahu a prázdný editor (skupina bez tabů).
    EmptyHome,
    /// Hledání bez výsledků.
    EmptySearch,
    /// Prázdný koš.
    EmptyTrash,
}

impl ArtSlot {
    /// Všechna místa v pevném pořadí.
    pub const ALL: [Self; 7] = [
        Self::PanelBottom,
        Self::HomeHorizon,
        Self::HomeBadge,
        Self::SidePanel,
        Self::EmptyHome,
        Self::EmptySearch,
        Self::EmptyTrash,
    ];
}

impl Illustrations {
    /// Název obrázku (soubor `<název>.png` a `<název>@2x.png`) pro místo `slot`; `None` =
    /// místo zůstane prázdné.
    pub fn file(self, slot: ArtSlot) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Ufo => Some(match slot {
                ArtSlot::PanelBottom => "krajina-panel",
                ArtSlot::HomeHorizon => "krajina-pas",
                ArtSlot::HomeBadge => "talir-maly",
                ArtSlot::SidePanel | ArtSlot::EmptySearch => "lupa",
                ArtSlot::EmptyHome => "talir",
                ArtSlot::EmptyTrash => "kos",
            }),
        }
    }

    /// Vznáší se obrázek místa `slot` (efekt `float`)? U UFO talíř: malý u nadpisu Domů
    /// a velký v prázdném domovském tabu; zaparkovaný talíř v krajině stojí.
    pub fn floats(self, slot: ArtSlot) -> bool {
        match self {
            Self::None => false,
            Self::Ufo => matches!(slot, ArtSlot::HomeBadge | ArtSlot::EmptyHome),
        }
    }
}

/// Skin tématu (tabulka `[skin]`): sada ikon sekcí a ilustrace. Výchozí je obojí vypnuté.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Skin {
    pub icons: IconSet,
    pub illustrations: Illustrations,
}

impl IconSet {
    /// Hodnota pro `theme.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Lucide => "lucide",
            Self::Space => "space",
        }
    }
}

impl Illustrations {
    /// Hodnota pro `theme.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Ufo => "ufo",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_skin_has_nothing() {
        let skin = Skin::default();
        for icon in SectionIcon::ALL {
            assert_eq!(skin.icons.phosphor(icon), None);
        }
        for slot in ArtSlot::ALL {
            assert_eq!(skin.illustrations.file(slot), None);
        }
    }

    #[test]
    fn the_space_set_names_every_section_icon() {
        let names: Vec<_> = SectionIcon::ALL
            .iter()
            .filter_map(|icon| IconSet::Space.phosphor(*icon))
            .collect();
        assert_eq!(
            names,
            [
                "planet",
                "binoculars",
                "rocket-launch",
                "moon-stars",
                "atom",
                "flying-saucer",
                "sparkle",
                "gear-six"
            ]
        );
        assert!(
            ArtSlot::ALL
                .iter()
                .all(|slot| Illustrations::Ufo.file(*slot).is_some())
        );
        let floating: Vec<_> = ArtSlot::ALL
            .into_iter()
            .filter(|slot| Illustrations::Ufo.floats(*slot))
            .collect();
        assert_eq!(floating, [ArtSlot::HomeBadge, ArtSlot::EmptyHome]);
        assert!(!Illustrations::None.floats(ArtSlot::EmptyHome));
    }
}
