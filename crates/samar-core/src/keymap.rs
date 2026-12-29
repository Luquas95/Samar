//! Klávesové zkratky: zápis `Ctrl+Shift+F`, výchozí zkratky akcí a jejich přepsání z `config.toml`.
//! Modul nezná UI; aplikace převádí stisk klávesy na [`Shortcut`] a hledá v [`Keymap`] akci.

use std::collections::BTreeMap;
use std::fmt;

/// Klávesa s modifikátory. `key` je malými písmeny: znak (`o`), nebo název (`tab`, `left`, `f5`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

const NAMED_KEYS: &[&str] = &[
    "tab",
    "enter",
    "space",
    "backspace",
    "delete",
    "left",
    "right",
    "up",
    "down",
    "home",
    "end",
    "pageup",
    "pagedown",
];

impl Shortcut {
    /// Přečte zápis jako `Ctrl+Shift+F` (velikost písmen se nerozlišuje). Zkratka musí mít
    /// modifikátor Ctrl nebo Alt, jinak by přebíjela psaní; výjimkou jsou klávesy `F1` až `F12`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let key = parts.pop().filter(|key| !key.is_empty())?.to_lowercase();
        let mut shortcut = Self {
            ctrl: false,
            shift: false,
            alt: false,
            key,
        };
        for part in parts {
            match part.to_lowercase().as_str() {
                "ctrl" | "control" => shortcut.ctrl = true,
                "shift" => shortcut.shift = true,
                "alt" => shortcut.alt = true,
                _ => return None,
            }
        }
        shortcut.key = match shortcut.key.as_str() {
            "esc" | "escape" => return None,
            "pgup" => "pageup".into(),
            "pgdn" => "pagedown".into(),
            other => other.to_owned(),
        };
        let single_char = shortcut.key.chars().count() == 1;
        let function_key = shortcut
            .key
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=12).contains(&n));
        let known = single_char || function_key || NAMED_KEYS.contains(&shortcut.key.as_str());
        let guarded = shortcut.ctrl || shortcut.alt || function_key;
        (known && guarded).then_some(shortcut)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        let mut chars = self.key.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => write!(f, "{}", c.to_uppercase()),
            _ => {
                // „pageup“ → „PageUp“, „f5“ → „F5“, „tab“ → „Tab“.
                let name = match self.key.as_str() {
                    "pageup" => "PageUp".to_owned(),
                    "pagedown" => "PageDown".to_owned(),
                    key => {
                        let mut chars = key.chars();
                        chars
                            .next()
                            .map(|c| c.to_uppercase().chain(chars).collect())
                            .unwrap_or_default()
                    }
                };
                write!(f, "{name}")
            }
        }
    }
}

/// Zkratky akcí. Akce se jmenují řetězcem (`quick-switcher`), stejně jako v `[keys]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keymap {
    bindings: Vec<(String, Shortcut)>,
}

impl Keymap {
    /// Sestaví zkratky z výchozích (`(akce, zápis)`) a přepsání z `config.toml`. Prázdný zápis
    /// akci odpojí. Neplatný zápis, neznámá akce nebo kolize dvou akcí na jedné zkratce se
    /// ohlásí varováním a platí výchozí zkratka (u kolize všech zúčastněných přepsání).
    pub fn build(
        defaults: &[(&str, &str)],
        overrides: &BTreeMap<String, String>,
    ) -> (Self, Vec<String>) {
        Self::build_named(defaults, overrides, str::to_owned)
    }

    /// Jako [`Self::build`]; varování jmenují akce podle `name` (název příkazu pro uživatele).
    pub fn build_named(
        defaults: &[(&str, &str)],
        overrides: &BTreeMap<String, String>,
        name: impl Fn(&str) -> String,
    ) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let default_of = |id: &str| {
            defaults
                .iter()
                .find(|(name, _)| *name == id)
                .map(|(_, s)| *s)
        };

        // `None` = akce odpojená.
        let mut chosen: BTreeMap<String, Option<Shortcut>> = BTreeMap::new();
        let mut overridden: Vec<String> = Vec::new();
        for (id, text) in overrides {
            if default_of(id).is_none() {
                warnings.push(format!("Zkratky: neznámá akce „{id}“."));
            } else if text.trim().is_empty() {
                chosen.insert(id.clone(), None);
                overridden.push(id.clone());
            } else if let Some(shortcut) = Shortcut::parse(text) {
                chosen.insert(id.clone(), Some(shortcut));
                overridden.push(id.clone());
            } else {
                warnings.push(format!(
                    "Zkratky: „{text}“ u akce „{}“ není platná zkratka, platí výchozí.",
                    name(id)
                ));
            }
        }
        for (id, text) in defaults {
            chosen
                .entry((*id).to_owned())
                .or_insert_with(|| Shortcut::parse(text));
        }

        // Kolize: přepsání, která se na zkratce potkají, se vrátí k výchozím hodnotám.
        loop {
            let mut owners: BTreeMap<&Shortcut, Vec<&String>> = BTreeMap::new();
            for (id, shortcut) in &chosen {
                if let Some(shortcut) = shortcut {
                    owners.entry(shortcut).or_default().push(id);
                }
            }
            let clashing: Vec<String> = owners
                .values()
                .filter(|ids| ids.len() > 1)
                .flat_map(|ids| ids.iter().filter(|id| overridden.contains(id)))
                .map(|id| (*id).clone())
                .collect();
            if clashing.is_empty() {
                break;
            }
            for id in clashing {
                warnings.push(format!(
                    "Zkratky: akce „{}“ má zkratku, kterou už používá jiná akce, platí výchozí.",
                    name(&id)
                ));
                overridden.retain(|other| *other != id);
                let default = default_of(&id).and_then(Shortcut::parse);
                chosen.insert(id, default);
            }
        }

        let bindings = defaults
            .iter()
            .filter_map(|(id, _)| {
                chosen
                    .get(*id)
                    .cloned()
                    .flatten()
                    .map(|shortcut| ((*id).to_owned(), shortcut))
            })
            .collect();
        (Self { bindings }, warnings)
    }

    /// Akce navázaná na zkratku.
    pub fn action(&self, shortcut: &Shortcut) -> Option<&str> {
        self.bindings
            .iter()
            .find(|(_, bound)| bound == shortcut)
            .map(|(id, _)| id.as_str())
    }

    pub fn shortcut(&self, action: &str) -> Option<&Shortcut> {
        self.bindings
            .iter()
            .find(|(id, _)| id == action)
            .map(|(_, shortcut)| shortcut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(text: &str) -> Shortcut {
        Shortcut::parse(text).unwrap()
    }

    fn overrides(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    const DEFAULTS: &[(&str, &str)] = &[
        ("open", "Ctrl+O"),
        ("find", "Ctrl+Shift+F"),
        ("next", "Ctrl+Tab"),
    ];

    #[test]
    fn parses_and_prints_shortcuts() {
        let s = shortcut("ctrl + shift + f");
        assert_eq!(
            (s.ctrl, s.shift, s.alt, s.key.as_str()),
            (true, true, false, "f")
        );
        assert_eq!(s.to_string(), "Ctrl+Shift+F");
        assert_eq!(shortcut("Alt+Left").to_string(), "Alt+Left");
        assert_eq!(shortcut("Ctrl+PgDn").to_string(), "Ctrl+PageDown");
        assert_eq!(shortcut("F5").to_string(), "F5");
        assert_eq!(shortcut("Ctrl+,").to_string(), "Ctrl+,");
    }

    #[test]
    fn refuses_unsafe_or_unknown_shortcuts() {
        for bad in [
            "",
            "Ctrl+",
            "O",
            "Shift+O",
            "Ctrl+Foo",
            "Meta+O",
            "Ctrl+Esc",
            "Ctrl+Shift+",
            "F13",
        ] {
            assert!(Shortcut::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn defaults_are_used_without_overrides() {
        let (keymap, warnings) = Keymap::build(DEFAULTS, &BTreeMap::new());
        assert!(warnings.is_empty());
        assert_eq!(keymap.action(&shortcut("Ctrl+O")), Some("open"));
        assert_eq!(keymap.shortcut("find"), Some(&shortcut("Ctrl+Shift+F")));
        assert_eq!(keymap.action(&shortcut("Ctrl+X")), None);
    }

    #[test]
    fn override_replaces_default_and_empty_value_unbinds() {
        let (keymap, warnings) =
            Keymap::build(DEFAULTS, &overrides(&[("open", "Alt+P"), ("next", "")]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(keymap.action(&shortcut("Alt+P")), Some("open"));
        assert_eq!(keymap.action(&shortcut("Ctrl+O")), None);
        assert_eq!(keymap.shortcut("next"), None);
    }

    #[test]
    fn invalid_and_unknown_entries_warn_and_keep_defaults() {
        let (keymap, warnings) = Keymap::build(
            DEFAULTS,
            &overrides(&[("open", "Ctrl+Nic"), ("nic", "Ctrl+Q")]),
        );
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(keymap.action(&shortcut("Ctrl+O")), Some("open"));
    }

    #[test]
    fn clash_with_another_action_reverts_the_override() {
        let (keymap, warnings) = Keymap::build(DEFAULTS, &overrides(&[("open", "Ctrl+Shift+F")]));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(keymap.action(&shortcut("Ctrl+O")), Some("open"));
        assert_eq!(keymap.action(&shortcut("Ctrl+Shift+F")), Some("find"));
    }

    #[test]
    fn two_overrides_on_one_shortcut_both_revert() {
        let (keymap, warnings) = Keymap::build(
            DEFAULTS,
            &overrides(&[("open", "Alt+X"), ("find", "Alt+X")]),
        );
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(keymap.action(&shortcut("Alt+X")), None);
        assert_eq!(keymap.action(&shortcut("Ctrl+O")), Some("open"));
    }

    #[test]
    fn swapping_two_shortcuts_is_allowed() {
        let (keymap, warnings) = Keymap::build(
            DEFAULTS,
            &overrides(&[("open", "Ctrl+Shift+F"), ("find", "Ctrl+O")]),
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(keymap.action(&shortcut("Ctrl+O")), Some("find"));
        assert_eq!(keymap.action(&shortcut("Ctrl+Shift+F")), Some("open"));
    }
}
