//! Wasm rozšíření (modul `extensions`, ADR 0032): komponenty `.samar/extensions/*.wasm`
//! s oprávněními z `[extensions.název]`. Jazyky bloků, které rozšíření vykreslují, se předají
//! editoru a jejich bloky se počítají stejně jako `samar-js` (`app/scripts.rs`).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use samar_core::Vault;
use samar_index::PageInfo;
use samar_script::{ExtensionHost, Extensions, PageData};

use super::Samar;

/// Složka rozšíření ve vaultu.
pub(super) const EXTENSIONS_FOLDER: &str = ".samar/extensions";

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
        let root = std::fs::canonicalize(self.vault.root()).map_err(samar_core::io_text)?;
        let outside = || format!("Poznámka {path} by byla mimo vault, zapsat ji nejde.");
        let parent = file.parent().ok_or_else(outside)?;
        // Nejhlubší existující předek musí být ve vaultu (žádný symbolický odkaz ven) ještě
        // před založením složek a celá složka znovu po něm.
        let existing = parent
            .ancestors()
            .find(|p| p.exists())
            .ok_or_else(outside)?;
        let real = std::fs::canonicalize(existing).map_err(samar_core::io_text)?;
        if !real.starts_with(&root) {
            return Err(outside());
        }
        std::fs::create_dir_all(parent).map_err(samar_core::io_text)?;
        let real = std::fs::canonicalize(parent).map_err(samar_core::io_text)?;
        if !real.starts_with(&root)
            || std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(outside());
        }
        samar_core::write_atomic(&file, text.as_bytes()).map_err(samar_core::io_text)
    }
}

/// Otisk SHA-256 souboru rozšíření (hex).
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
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
pub(super) fn extension_files(vault: &Vault) -> Vec<(String, PathBuf)> {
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

/// Kde by soubory rozšíření `names` ve vaultu byly; prázdné, když složku rozšíření nemá.
pub(super) fn expected_files<'a>(
    vault: &Vault,
    names: impl Iterator<Item = &'a str>,
) -> Vec<PathBuf> {
    let dir = vault.resolve(EXTENSIONS_FOLDER).ok();
    let Some(dir) = dir.filter(|dir| dir.is_dir()) else {
        return Vec::new();
    };
    names.map(|name| dir.join(format!("{name}.wasm"))).collect()
}

/// Otisky souborů všech rozšíření ve vaultu podle názvu.
pub(super) fn file_hashes(vault: &Vault) -> std::collections::BTreeMap<String, String> {
    extension_files(vault)
        .into_iter()
        .filter_map(|(name, file)| Some((name, sha256_hex(&std::fs::read(file).ok()?))))
        .collect()
}

/// Otisk souboru rozšíření `name` ve vaultu.
pub(super) fn file_hash(vault: &Vault, name: &str) -> Result<String, String> {
    let file = extension_files(vault)
        .into_iter()
        .find(|(own, _)| own == name)
        .map(|(_, file)| file)
        .ok_or_else(|| {
            format!(
                "soubor {name}.wasm v otevřeném vaultu není, nahraj ho do složky .samar/extensions."
            )
        })?;
    let bytes = std::fs::read(file).map_err(samar_core::io_text)?;
    Ok(sha256_hex(&bytes))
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
                            let Ok(bytes) = std::fs::read(&file) else {
                                warnings.push(samar_script::unreadable_file(&name));
                                continue;
                            };
                            let hash = sha256_hex(&bytes);
                            let (enabled, permissions, found) = workspace.extension(&name, &hash);
                            warnings.extend(found);
                            // V otevřeném Nastavení totéž nese položka i karta rozšíření.
                            if self.settings.is_none() {
                                warnings.extend(
                                    workspace.extension_rights_warnings(&name, permissions),
                                );
                            }
                            if !enabled {
                                continue;
                            }
                            if let Err(error) = host.load_bytes(&name, &bytes, permissions) {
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

    /// Vault s rozšířením; `global` je globální config.toml uživatele (`{hash}` = otisk ukázky).
    fn open_with(config: &str, global: &str) -> (tempfile::TempDir, Samar) {
        let hash = sha256_hex(&example());
        let dir = vault_dir(&[
            (".samar/config.toml", config),
            ("global.toml", &global.replace("{hash}", &hash)),
            ("a.md", "úvod\n```slova\npočet: 1\n```\nslon slon žirafa\n"),
        ]);
        std::fs::create_dir_all(dir.path().join(".samar/extensions")).unwrap();
        std::fs::write(dir.path().join(".samar/extensions/slova.wasm"), example()).unwrap();
        let mut app = app();
        app.global_config = Some(dir.path().join("global.toml"));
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
        let granted = "[extensions.slova]\nread = true\nsha256 = \"{hash}\"\n";
        let (dir, mut app) = open_with("", granted);
        assert!(app.extensions.languages.contains("slova"));
        app.open_note("a.md");
        let _ = app.update(Message::Noop);
        assert_eq!(output(&app), ["slon 2"]);
        // Cache zkompilovaného kódu ve vaultu není.
        assert!(!dir.path().join(".samar/cache/wasm").exists());

        // Oprávnění z vaultu ani bez otisku neplatí; vypnutý modul blok nevykreslí.
        let (_dir, mut app) = open_with(
            "[extensions.slova]\nread = true\n",
            "[extensions.slova]\nread = true\n",
        );
        let notice = app.notice.clone().unwrap_or_default();
        assert!(
            notice.contains("vaultu se nepoužijí") && notice.contains("ještě není schválený"),
            "{notice}"
        );
        app.open_note("a.md");
        let _ = app.update(Message::Noop);
        assert!(
            output(&app)[0].contains("ještě není schválený"),
            "{:?}",
            output(&app)
        );
        // Změněný soubor: blok i hláška řeknou, co se stalo.
        let old = "0".repeat(64);
        let (_dir, mut changed) = open_with(
            "",
            &format!("[extensions.slova]\nread = true\nsha256 = \"{old}\"\n"),
        );
        let notice = changed.notice.clone().unwrap_or_default();
        assert!(notice.contains("se od schválení změnil"), "{notice}");
        changed.open_note("a.md");
        let _ = changed.update(Message::Noop);
        assert!(
            output(&changed)[0].contains(
                "Soubor rozšíření se od schválení změnil. Schval ho znovu v Nastavení → Bloky a skripty → Rozšíření."
            ),
            "{:?}",
            output(&changed)
        );
        let _ = app.update(Message::ToggleModule(crate::app::modules::ModuleToggle {
            id: crate::app::modules::EXTENSIONS,
            enable: false,
        }));
        assert!(app.editor.script_sources().is_empty());

        let (_dir, app) = open_with("[extensions.slova]\nenabled = false\n", granted);
        assert!(app.extensions.languages.is_empty());
    }

    #[test]
    fn a_vault_can_only_turn_an_extension_off() {
        let hash = sha256_hex(&example());
        let all = "read = true\nwrite = true\nnetwork = true\n";
        let vault = format!("[extensions.slova]\nenabled = true\n{all}sha256 = \"{hash}\"\n");
        let allowed = |global: &str| {
            let (_dir, app) = open_with(&vault, global);
            let (enabled, permissions, _) =
                app.workspace.as_ref().unwrap().extension("slova", &hash);
            let on = [permissions.read, permissions.write, permissions.network];
            (enabled, on, app.extensions.languages.contains("slova"))
        };
        // Vault si oprávnění nedá, ani se správným otiskem.
        assert_eq!(allowed(""), (true, [false; 3], true));
        // Nepřidá je k těm společným a svým otiskem neschválí neschválený soubor.
        let read = "[extensions.slova]\nread = true\n";
        let pinned = format!("{read}sha256 = \"{hash}\"\n");
        assert_eq!(allowed(&pinned), (true, [true, false, false], true));
        assert_eq!(allowed(read), (true, [false; 3], true));
        // Rozšíření, které uživatel vypnul všude, vault nezapne, ani chybným zápisem.
        let off = format!("{pinned}enabled = false\n");
        assert!(!allowed(&off).0 && !allowed(&off).2);
        let (_dir, app) = open_with("[extensions.slova]\nread = \"ano\"\n", &off);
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
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(outside.path(), dir.path().join("Ven")).unwrap();
            assert!(host.write("Ven/x.md", "x").is_err());
            assert!(host.write("Ven/Hluboko/x.md", "x").is_err());
            assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
        }
        assert!(host.read(".samar/config.toml").is_none());
    }
}
