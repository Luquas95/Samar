//! Moduly (ADR 0009): seznam vestavěných modulů se stavem z `[modules]` a jejich zapínání.
//!
//! Manifesty (id, název, popis, závislosti) jsou sdílené s desktopem
//! (`samar_core::BUILTIN_MODULES`), pravidla závislostí taky (`samar_core::Registry`). Zápis jde
//! do nastavení vaultu (`write_module`), takže vypnutý modul platí i na desktopu.

use samar_core::{Registry, Toggle, VaultConfig, manifest_registry, write_module};

use crate::dto::{ModuleInfoDto, ModuleToggleDto};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};

/// Registr modulů nastavený podle konfigurace vaultu.
pub(crate) fn configured(config: &VaultConfig) -> Registry {
    let (modules, _) = config.modules();
    let mut registry = manifest_registry();
    registry.configure(&modules);
    registry
}

/// Je modul `id` podle konfigurace zapnutý (i se závislostmi)?
pub(crate) fn enabled(config: &VaultConfig, id: &str) -> bool {
    configured(config).is_enabled(id)
}

/// `modules()`: všechny vestavěné moduly v pořadí Nastavení.
pub fn modules(state: &VaultState) -> Vec<ModuleInfoDto> {
    let registry = configured(&lock(&state.config).config);
    registry
        .manifests()
        .map(|manifest| ModuleInfoDto {
            id: manifest.id.to_owned(),
            name: manifest.name.to_owned(),
            description: manifest.description.to_owned(),
            depends: manifest.depends.iter().map(|d| (*d).to_owned()).collect(),
            enabled: registry.is_enabled(manifest.id),
            default_enabled: manifest.default_enabled,
        })
        .collect()
}

/// `setModule()`: zapne (i se závislostmi) nebo vypne modul. Vypnutí modulu, na kterém závisí
/// jiné zapnuté, bez `force` nic nezmění a vrátí `needs-confirmation` se seznamem.
pub fn set_module(
    state: &VaultState,
    id: &str,
    enabled: bool,
    force: bool,
) -> FfiResult<ModuleToggleDto> {
    let mut registry = configured(&lock(&state.config).config);
    let result = match registry.set_enabled(id, enabled, force) {
        Toggle::Unknown => ModuleToggleDto {
            status: "unknown".to_owned(),
            changed: Vec::new(),
            dependents: Vec::new(),
            warnings: Vec::new(),
        },
        Toggle::NeedsConfirmation(dependents) => ModuleToggleDto {
            status: "needs-confirmation".to_owned(),
            changed: Vec::new(),
            dependents: dependents.iter().map(|d| (*d).to_owned()).collect(),
            warnings: Vec::new(),
        },
        Toggle::Done(changed) => {
            let file = state.vault.config_file();
            let below = lock(&state.config).layers.global.clone();
            for module in &changed {
                write_module(&file, module, registry.is_enabled(module), &below)
                    .map_err(|message| FfiError::new(ErrorCode::Config, message))?;
            }
            let warnings = if changed.is_empty() {
                Vec::new()
            } else {
                state.reload_config()
            };
            ModuleToggleDto {
                status: "done".to_owned(),
                changed: changed.iter().map(|d| (*d).to_owned()).collect(),
                dependents: Vec::new(),
                warnings,
            }
        }
    };
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;
    use samar_core::module_ids;

    fn state_of(vault: &TestVault, id: &str) -> bool {
        modules(&vault.state)
            .into_iter()
            .find(|m| m.id == id)
            .is_some_and(|m| m.enabled)
    }

    #[test]
    fn every_builtin_module_is_listed_and_on_by_default() {
        let vault = TestVault::new(&[]);
        let list = modules(&vault.state);
        assert_eq!(list.len(), samar_core::BUILTIN_MODULES.len());
        assert!(list.iter().all(|m| m.enabled && m.default_enabled));
        let calendar = list
            .iter()
            .find(|m| m.id == module_ids::CALENDAR)
            .expect("kalendář");
        assert_eq!(calendar.depends, [module_ids::DAILY_NOTES]);
    }

    #[test]
    fn disabling_asks_about_dependents_and_writes_the_vault_config() {
        let vault = TestVault::new(&[]);
        let asked = set_module(&vault.state, module_ids::DAILY_NOTES, false, false).expect("modul");
        assert_eq!(asked.status, "needs-confirmation");
        assert_eq!(asked.dependents, [module_ids::CALENDAR]);
        assert!(state_of(&vault, module_ids::DAILY_NOTES));

        let done = set_module(&vault.state, module_ids::DAILY_NOTES, false, true).expect("modul");
        assert_eq!(done.status, "done");
        assert!(!state_of(&vault, module_ids::DAILY_NOTES));
        assert!(!state_of(&vault, module_ids::CALENDAR));
        let config = std::fs::read_to_string(vault.state.vault.config_file()).expect("nastavení");
        assert!(config.contains("daily-notes = false"), "{config}");

        let back = set_module(&vault.state, module_ids::CALENDAR, true, false).expect("modul");
        assert_eq!(back.status, "done");
        assert!(
            state_of(&vault, module_ids::CALENDAR) && state_of(&vault, module_ids::DAILY_NOTES)
        );
        // Výchozí stav se do nastavení vaultu nezapisuje: po návratu tam žádný modul není.
        let config = std::fs::read_to_string(vault.state.vault.config_file()).expect("nastavení");
        assert!(
            !config.contains("daily-notes") && !config.contains("calendar"),
            "{config}"
        );
        assert_eq!(
            set_module(&vault.state, "neznámý", true, false)
                .expect("modul")
                .status,
            "unknown"
        );
    }
}
