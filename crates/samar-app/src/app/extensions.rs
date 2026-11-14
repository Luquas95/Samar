//! Wasm rozšíření (modul `extensions`, ADR 0032): komponenty `.samar/extensions/*.wasm`
//! s oprávněními z `[extensions.název]`. Jazyky bloků, které rozšíření vykreslují, se předají
//! editoru a jejich bloky se počítají stejně jako `samar-js` (`app/scripts.rs`).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use samar_core::Vault;
use samar_index::PageInfo;
use samar_script::{ExtensionHost, Extensions, PageData, Permissions};

use super::Samar;

/// Složka rozšíření ve vaultu.
const EXTENSIONS_FOLDER: &str = ".samar/extensions";

/// Načtená rozšíření a jazyky jejich bloků.
#[derive(Debug, Default)]
pub(super) struct ExtensionState {
    pub host: Option<Extensions>,
    pub languages: BTreeSet<String>,
}

/// Přístup rozšíření k vaultu: poznámky z indexu, čtení a zápis jen `.md` mimo skryté složky.
pub(super) struct VaultExtensionHost {
    pub vault: Vault,
    pub pages: Arc<Vec<PageInfo>>,
}

impl ExtensionHost for VaultExtensionHost {
    fn pages(&self) -> Vec<PageData> {
        self.pages
            .iter()
            .map(|info| {
                let page = super::scripts::page_of(info);
                PageData {
                    path: page.path,
                    name: page.name,
                    folder: page.folder,
                    title: page.title,
                    tags: page.tags,
                    props: info.props.clone(),
                    mtime: page.mtime,
                }
            })
            .collect()
    }

    fn read(&self, path: &str) -> Option<String> {
        let file = self.vault.resolve_note(path).ok()?;
        std::fs::read_to_string(file).ok()
    }

    fn write(&self, path: &str, text: &str) -> Result<(), String> {
        let file = self.vault.resolve_note(path).map_err(|e| e.to_string())?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        samar_core::write_atomic(&file, text.as_bytes()).map_err(|e| e.to_string())
    }
}

/// Cache zkompilovaných rozšíření ve složce uživatele (`$XDG_CACHE_HOME/samar/wasm`), nikdy ve
/// vaultu, který může být sdílený. Bez ní (testy, chybí domovská složka) se kompiluje vždy.
fn wasm_cache_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("samar").join("wasm"))
}

/// Soubory `.wasm` ve složce rozšíření (bez symbolických odkazů), seřazené.
fn extension_files(vault: &Vault) -> Vec<(String, PathBuf)> {
    let Ok(dir) = vault.resolve(EXTENSIONS_FOLDER) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".wasm")?.to_owned();
            Some((stem, e.path()))
        })
        .collect();
    files.sort();
    files
}

impl Samar {
    /// Načte rozšíření vaultu (je-li modul zapnutý) a předá editoru jejich jazyky bloků.
    pub(super) fn load_extensions(&mut self) {
        let mut state = ExtensionState::default();
        let mut warnings = Vec::new();
        if let Some(workspace) = self
            .workspace
            .as_ref()
            .filter(|_| self.module_on(super::modules::EXTENSIONS))
        {
            let vault = workspace.vault();
            let files = extension_files(vault);
            if !files.is_empty() {
                let cache = wasm_cache_dir();
                match Extensions::new(cache.as_deref()) {
                    Ok(mut host) => {
                        for (name, file) in files {
                            let (settings, warning) = workspace.extension(&name);
                            warnings.extend(warning);
                            if settings.enabled == Some(false) {
                                continue;
                            }
                            let permissions = Permissions {
                                read: settings.read,
                                write: settings.write,
                                network: settings.network,
                            };
                            if let Err(error) = host.load(&name, &file, permissions) {
                                warnings.push(error);
                            }
                        }
                        state.languages = host.languages().map(ToOwned::to_owned).collect();
                        state.host = Some(host);
                    }
                    Err(error) => warnings.push(error),
                }
            }
        }
        let languages = Arc::new(state.languages.clone());
        self.extensions = state;
        self.editor.set_extension_languages(languages.clone());
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(crate::workspace::Workspace::parked_editor_mut)
        {
            editor.set_extension_languages(languages);
        }
        if !warnings.is_empty() {
            self.notice = Some(warnings.join(" "));
        }
        self.rerun_scripts();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Message;
    use crate::app::tests::{app, vault_dir};

    fn example() -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/extensions/slova.wasm");
        std::fs::read(path).unwrap()
    }

    fn open_with(config: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[
            (".samar/config.toml", config),
            ("a.md", "úvod\n```slova\npočet: 1\n```\nslon slon žirafa\n"),
        ]);
        std::fs::create_dir_all(dir.path().join(".samar/extensions")).unwrap();
        std::fs::write(dir.path().join(".samar/extensions/slova.wasm"), example()).unwrap();
        let mut app = app();
        let _ = app.open_vault(dir.path());
        (dir, app)
    }

    fn output(app: &Samar) -> Vec<String> {
        let sources = app.editor.script_sources();
        let Some(view) = sources.first().and_then(|s| app.editor.scripts().get(s)) else {
            return Vec::new();
        };
        let mut out: Vec<String> = view
            .nodes
            .iter()
            .filter_map(|node| match node {
                samar_script::Node::Table { rows, .. } => Some(
                    rows.iter()
                        .flatten()
                        .map(|cell| {
                            cell.iter()
                                .map(samar_script::Inline::label)
                                .collect::<String>()
                        })
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
                _ => None,
            })
            .collect();
        out.extend(view.error.clone());
        out
    }

    #[test]
    fn extension_blocks_render_with_permissions_from_the_config() {
        let (dir, mut app) = open_with("[extensions.slova]\nread = true\n");
        assert!(app.extensions.languages.contains("slova"));
        app.open_note("a.md");
        let _ = app.update(Message::Noop);
        assert_eq!(output(&app), ["slon 2"]);
        // Cache zkompilovaného kódu ve vaultu není.
        assert!(!dir.path().join(".samar/cache/wasm").exists());

        // Bez oprávnění rozšíření poznámku nepřečte; vypnutý modul blok nevykreslí.
        let (_dir, mut app) = open_with("");
        app.open_note("a.md");
        let _ = app.update(Message::Noop);
        assert!(
            output(&app)[0].contains("nemá oprávnění read"),
            "{:?}",
            output(&app)
        );
        let _ = app.update(Message::ToggleModule(crate::app::modules::ModuleToggle {
            id: crate::app::modules::EXTENSIONS,
            enable: false,
        }));
        assert!(app.editor.script_sources().is_empty());

        let (_dir, app) = open_with("[extensions.slova]\nenabled = false\n");
        assert!(app.extensions.languages.is_empty());
    }

    #[test]
    fn writes_stay_inside_the_vault_and_in_notes() {
        let dir = vault_dir(&[("a.md", "x")]);
        let host = VaultExtensionHost {
            vault: Vault::open(dir.path()).unwrap(),
            pages: Arc::default(),
        };
        host.write("Nová/b.md", "obsah").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Nová/b.md")).unwrap(),
            "obsah"
        );
        assert!(host.write("../ven.md", "x").is_err());
        assert!(host.write(".samar/config.toml", "x").is_err());
        assert_eq!(host.read("a.md").as_deref(), Some("x"));
        assert!(host.read(".samar/config.toml").is_none());
    }
}
