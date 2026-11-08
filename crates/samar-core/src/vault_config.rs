//! Čtení `vault/.samar/config.toml`. Zatím jen volby, které potřebuje navigace; celé schéma
//! voleb a okno Nastavení přijdou podle ADR 0010 a tenhle soubor převezmou.

use std::collections::BTreeMap;
use std::fs;

use serde::Deserialize;

use crate::vault::Vault;

/// Režim editoru poznámky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    /// Čistý Markdown se zvýrazněním syntaxe.
    Source,
    /// Značky se skrývají mimo řádky s kurzorem, obrázky a bloky se vykreslují na místě.
    #[default]
    LivePreview,
    /// Plně vykreslený dokument jen pro čtení: nic se nerozbaluje do zdroje.
    Reading,
}

impl EditorMode {
    /// Přepnutí Zdroj ↔ Live Preview; z čtení vede do Live Preview.
    pub fn toggled(self) -> Self {
        match self {
            Self::Source | Self::Reading => Self::LivePreview,
            Self::LivePreview => Self::Source,
        }
    }

    /// Přepnutí do čtení a zpět: z čtení se vrací `back` (režim, ze kterého se do čtení přešlo).
    pub fn toggled_reading(self, back: Self) -> Self {
        match self {
            Self::Reading if back != Self::Reading => back,
            Self::Reading => Self::LivePreview,
            _ => Self::Reading,
        }
    }

    /// Lze v režimu psát?
    pub fn is_editable(self) -> bool {
        self != Self::Reading
    }

    /// Režim podle názvu v konfiguraci nebo ve frontmatteru (`source`, `live-preview`, `reading`).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "source" => Some(Self::Source),
            "live-preview" => Some(Self::LivePreview),
            "reading" => Some(Self::Reading),
            _ => None,
        }
    }
}

/// Klíč frontmatteru, který určí režim poznámky: `samar-mode: reading`.
pub const MODE_PROPERTY: &str = "samar-mode";

/// Pravidlo výchozího režimu (`[[editor.rule]]`): platí pro složku (`folder`, včetně podsložek)
/// nebo pro vzor cesty (`pattern`, viz `glob`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModeRule {
    folder: Option<String>,
    pattern: Option<String>,
    mode: EditorMode,
}

impl ModeRule {
    /// Přečte jedno pravidlo; chybné (bez režimu, bez složky i vzoru) se přeskočí.
    fn parse(value: &toml::Value) -> Option<Self> {
        let table = value.as_table()?;
        let text = |key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .map(|text| text.trim().trim_matches('/').to_owned())
                .filter(|text| !text.is_empty())
        };
        let mode = EditorMode::parse(table.get("mode")?.as_str()?)?;
        let rule = Self {
            folder: text("folder"),
            pattern: text("pattern"),
            mode,
        };
        (rule.folder.is_some() || rule.pattern.is_some()).then_some(rule)
    }

    fn matches(&self, relative: &str) -> bool {
        let in_folder = self.folder.as_deref().is_some_and(|folder| {
            relative
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
        });
        in_folder
            || self
                .pattern
                .as_deref()
                .is_some_and(|pattern| crate::glob::matches(pattern, relative))
    }
}

/// Sekce `[editor]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct EditorSection {
    #[serde(default)]
    mode: Option<String>,
    /// Pravidla `[[editor.rule]]`; čtou se po jednom, takže chybné pravidlo nezahodí ostatní.
    #[serde(default)]
    rule: Vec<toml::Value>,
}

/// Sekce `[links]`: náhled odkazu po najetí myší.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct LinksSection {
    /// Ukazovat náhled cíle po najetí na odkaz (výchozí ano).
    #[serde(default)]
    preview: Option<bool>,
    /// Prodleva před náhledem v milisekundách (výchozí 500).
    #[serde(default, rename = "preview-delay")]
    preview_delay: Option<u64>,
}

/// Sekce `[formatting]`: barvy tagů, výchozí zvýraznění a emoji.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct FormattingSection {
    /// Každý tag má vlastní barvu z názvu (výchozí ano).
    #[serde(default, rename = "colored-tags")]
    colored_tags: Option<bool>,
    /// Název barvy z `[highlight]` v `theme.toml` pro `==zvýraznění==` (výchozí `yellow`).
    #[serde(default, rename = "default-highlight")]
    default_highlight: Option<String>,
    /// Doplňování emoji po `:` (výchozí ano).
    #[serde(default, rename = "emoji-completion")]
    emoji_completion: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct VaultConfig {
    /// Poznámka otevřená při startu (relativní cesta, `.md` lze vynechat).
    #[serde(default)]
    pub homepage: Option<String>,
    /// Přepsání klávesových zkratek: `[keys]` s dvojicemi `akce = "Ctrl+O"`.
    #[serde(default)]
    keys: BTreeMap<String, toml::Value>,
    /// Výchozí režim editoru: `[editor] mode = "live-preview"`, `"source"` nebo `"reading"`.
    #[serde(default)]
    editor: EditorSection,
    /// Náhled odkazů: `[links] preview = true`, `preview-delay = 500`.
    #[serde(default)]
    links: LinksSection,
    /// Formátování: `[formatting] colored-tags = true`, `default-highlight = "yellow"`,
    /// `emoji-completion = true`.
    #[serde(default)]
    formatting: FormattingSection,
}

impl VaultConfig {
    /// Načte konfiguraci vaultu. Chybějící soubor nebo neplatná hodnota dá výchozí hodnoty,
    /// ostatní klíče se ignorují.
    pub fn load(vault: &Vault) -> Self {
        let text = fs::read_to_string(vault.config_file()).unwrap_or_default();
        let mut config: Self = toml::from_str(&text).unwrap_or_default();
        config.homepage = config
            .homepage
            .map(|page| page.trim().to_owned())
            .filter(|page| !page.is_empty());
        config
    }

    /// Výchozí režim editoru; chybějící nebo neznámá hodnota dá Live Preview.
    pub fn editor_mode(&self) -> EditorMode {
        self.editor
            .mode
            .as_deref()
            .and_then(EditorMode::parse)
            .unwrap_or_default()
    }

    /// Prodleva před náhledem odkazu po najetí myší; `None`, když je náhled vypnutý
    /// (`[links] preview = false`). Prodleva je nejméně 100 ms a nejvýše 5 s.
    pub fn link_preview(&self) -> Option<std::time::Duration> {
        if self.links.preview == Some(false) {
            return None;
        }
        let millis = self.links.preview_delay.unwrap_or(500).clamp(100, 5000);
        Some(std::time::Duration::from_millis(millis))
    }

    /// Mají tagy vlastní barvy podle názvu? (`[formatting] colored-tags`, výchozí ano.)
    pub fn colored_tags(&self) -> bool {
        self.formatting.colored_tags.unwrap_or(true)
    }

    /// Název barvy zvýraznění `==text==` (`[formatting] default-highlight`, výchozí `yellow`).
    pub fn default_highlight(&self) -> &str {
        self.formatting
            .default_highlight
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("yellow")
    }

    /// Nabízet emoji po napsání `:` a dvou znaků? (`[formatting] emoji-completion`, výchozí ano.)
    pub fn emoji_completion(&self) -> bool {
        self.formatting.emoji_completion.unwrap_or(true)
    }

    /// Režim podle prvního pravidla `[[editor.rule]]`, které platí pro poznámku `relative`
    /// (cesta od kořene vaultu s `/`).
    pub fn rule_mode(&self, relative: &str) -> Option<EditorMode> {
        self.editor
            .rule
            .iter()
            .filter_map(ModeRule::parse)
            .find(|rule| rule.matches(relative))
            .map(|rule| rule.mode)
    }

    /// Přepsání zkratek z `[keys]` a varování k hodnotám, které nejsou text.
    pub fn key_overrides(&self) -> (BTreeMap<String, String>, Vec<String>) {
        let mut overrides = BTreeMap::new();
        let mut warnings = Vec::new();
        for (action, value) in &self.keys {
            match value.as_str() {
                Some(text) => {
                    overrides.insert(action.clone(), text.to_owned());
                }
                None => warnings.push(format!("Zkratky: hodnota u akce „{action}“ musí být text.")),
            }
        }
        (overrides, warnings)
    }

    /// Cesta homepage jako poznámky vaultu (doplní `.md`), je-li nastavená a existuje.
    pub fn homepage_note(&self, vault: &Vault) -> Option<String> {
        let page = self.homepage.as_deref()?;
        let relative = if page.to_lowercase().ends_with(".md") {
            page.to_owned()
        } else {
            format!("{page}.md")
        };
        vault
            .resolve_note(&relative)
            .ok()
            .filter(|path| path.is_file())
            .map(|_| relative)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault_with(config: &str) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        fs::write(vault.config_file(), config).unwrap();
        (dir, vault)
    }

    #[test]
    fn reads_homepage_and_ignores_other_keys() {
        let (_dir, vault) =
            vault_with("theme = \"x\"\nhomepage = \" Domov \"\n[editor]\nsize = 3\n");
        assert_eq!(VaultConfig::load(&vault).homepage.as_deref(), Some("Domov"));
    }

    #[test]
    fn editor_mode_defaults_to_live_preview_and_reads_the_config() {
        let (_dir, vault) = vault_with("");
        assert_eq!(
            VaultConfig::load(&vault).editor_mode(),
            EditorMode::LivePreview
        );
        let (_dir, vault) = vault_with("[editor]\nmode = \"source\"\n");
        assert_eq!(VaultConfig::load(&vault).editor_mode(), EditorMode::Source);
        let (_dir, vault) = vault_with("[editor]\nmode = \"nesmysl\"\n");
        assert_eq!(
            VaultConfig::load(&vault).editor_mode(),
            EditorMode::LivePreview
        );
        assert_eq!(EditorMode::Source.toggled(), EditorMode::LivePreview);
        assert_eq!(EditorMode::Reading.toggled(), EditorMode::LivePreview);
        let (_dir, vault) = vault_with("[editor]\nmode = \"Reading\"\n");
        assert_eq!(VaultConfig::load(&vault).editor_mode(), EditorMode::Reading);
    }

    #[test]
    fn reading_toggle_returns_to_the_previous_mode() {
        let source = EditorMode::Source;
        assert_eq!(source.toggled_reading(source), EditorMode::Reading);
        assert_eq!(EditorMode::Reading.toggled_reading(source), source);
        assert_eq!(
            EditorMode::Reading.toggled_reading(EditorMode::Reading),
            EditorMode::LivePreview
        );
        assert!(source.is_editable());
        assert!(!EditorMode::Reading.is_editable());
    }

    #[test]
    fn rules_match_folders_and_patterns_and_the_first_one_wins() {
        let (_dir, vault) = vault_with(
            "[[editor.rule]]\nfolder = \"Archiv/\"\nmode = \"reading\"\n\
             [[editor.rule]]\npattern = \"*.log.md\"\nmode = \"source\"\n\
             [[editor.rule]]\nfolder = \"Archiv/Nove\"\nmode = \"live-preview\"\n",
        );
        let config = VaultConfig::load(&vault);
        assert_eq!(config.rule_mode("Archiv/a.md"), Some(EditorMode::Reading));
        assert_eq!(
            config.rule_mode("Archiv/Nove/a.md"),
            Some(EditorMode::Reading)
        );
        assert_eq!(config.rule_mode("X/y.log.md"), Some(EditorMode::Source));
        assert_eq!(config.rule_mode("Archiv.md"), None);
        assert_eq!(config.rule_mode("Jine/a.md"), None);
    }

    #[test]
    fn broken_rules_are_skipped_without_losing_the_others() {
        let (_dir, vault) = vault_with(
            "homepage = \"D\"\n[[editor.rule]]\nmode = \"reading\"\n\
             [[editor.rule]]\nfolder = \"A\"\nmode = \"nesmysl\"\n\
             [[editor.rule]]\nfolder = 5\nmode = \"reading\"\n\
             [[editor.rule]]\nfolder = \"B\"\nmode = \"reading\"\n",
        );
        let config = VaultConfig::load(&vault);
        assert_eq!(config.homepage.as_deref(), Some("D"));
        assert_eq!(config.rule_mode("A/a.md"), None);
        assert_eq!(config.rule_mode("B/a.md"), Some(EditorMode::Reading));
    }

    #[test]
    fn broken_or_missing_config_gives_defaults() {
        let (_dir, vault) = vault_with("homepage = [");
        assert_eq!(VaultConfig::load(&vault), VaultConfig::default());
        let (_dir, vault) = vault_with("homepage = 5");
        assert_eq!(VaultConfig::load(&vault), VaultConfig::default());
        let (_dir, vault) = vault_with("homepage = \"  \"");
        assert_eq!(VaultConfig::load(&vault).homepage, None);
    }

    #[test]
    fn reads_key_overrides_and_reports_non_text_values() {
        let (_dir, vault) =
            vault_with("homepage = \"D\"\n[keys]\nquick-switcher = \"Alt+O\"\nbad = 5\n");
        let config = VaultConfig::load(&vault);
        assert_eq!(config.homepage.as_deref(), Some("D"));
        let (overrides, warnings) = config.key_overrides();
        assert_eq!(
            overrides.get("quick-switcher").map(String::as_str),
            Some("Alt+O")
        );
        assert_eq!(overrides.len(), 1);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn homepage_note_needs_an_existing_file() {
        let (_dir, vault) = vault_with("homepage = \"Domov\"");
        let config = VaultConfig::load(&vault);
        assert_eq!(config.homepage_note(&vault), None);
        fs::write(vault.root().join("Domov.md"), "x").unwrap();
        assert_eq!(config.homepage_note(&vault).as_deref(), Some("Domov.md"));

        let (_dir, vault) = vault_with("homepage = \"../ven.md\"");
        assert_eq!(VaultConfig::load(&vault).homepage_note(&vault), None);
    }

    #[test]
    fn link_preview_is_on_by_default_and_configurable() {
        use std::time::Duration;
        let (_dir, vault) = vault_with("");
        assert_eq!(
            VaultConfig::load(&vault).link_preview(),
            Some(Duration::from_millis(500))
        );
        let (_dir, vault) = vault_with("[links]\npreview-delay = 20\n");
        assert_eq!(
            VaultConfig::load(&vault).link_preview(),
            Some(Duration::from_millis(100))
        );
        let (_dir, vault) = vault_with("[links]\npreview = false\n");
        assert_eq!(VaultConfig::load(&vault).link_preview(), None);
    }

    #[test]
    fn formatting_defaults_and_overrides() {
        let (_dir, vault) = vault_with("");
        let config = VaultConfig::load(&vault);
        assert!(config.colored_tags());
        assert!(config.emoji_completion());
        assert_eq!(config.default_highlight(), "yellow");

        let (_dir, vault) = vault_with(
            "[formatting]\ncolored-tags = false\ndefault-highlight = \" green \"\nemoji-completion = false\n",
        );
        let config = VaultConfig::load(&vault);
        assert!(!config.colored_tags());
        assert!(!config.emoji_completion());
        assert_eq!(config.default_highlight(), "green");

        let (_dir, vault) = vault_with("[formatting]\ndefault-highlight = \"\"\n");
        assert_eq!(VaultConfig::load(&vault).default_highlight(), "yellow");
    }
}
