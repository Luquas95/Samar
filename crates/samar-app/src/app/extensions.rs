//! Wasm rozšíření (modul `extensions`, ADR 0032): komponenty `.samar/extensions/*.wasm`
//! s oprávněními z `[extensions.název]`. Jazyky bloků, které rozšíření vykreslují, se předají
//! editoru a jejich bloky se počítají stejně jako `samar-js` (`app/scripts.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use samar_core::Vault;
use samar_index::PageInfo;
use samar_script::{ExtensionHost, Extensions, FileProblem, PageData};

use super::Samar;

/// Složka rozšíření ve vaultu.
pub(super) const EXTENSIONS_FOLDER: &str = ".samar/extensions";

/// Načtená rozšíření a jazyky jejich bloků.
#[derive(Debug, Default)]
pub(super) struct ExtensionState {
    pub host: Option<Extensions>,
    pub languages: BTreeSet<String>,
    /// Bloky zapnutých rozšíření, jejichž soubor nejde načíst, a chyba, kterou ukážou. Jazyky
    /// takového souboru zjistit nejde, blok se proto pozná podle názvu rozšíření.
    pub failed: BTreeMap<String, String>,
    /// Jak dopadlo ověření souborů podle otisku: stejný otisk = stejný výsledek.
    checked: BTreeMap<String, Result<(), FileProblem>>,
}

impl ExtensionState {
    /// Proč soubor s otiskem `hash` nejde načíst; `None` = jde, nebo ho nikdo neověřil.
    pub(super) fn problem(&self, hash: &str) -> Option<FileProblem> {
        self.checked.get(hash)?.err()
    }
}

/// Kde se rozšíření spravují; tím končí hlášky ve stavovém řádku.
const SETTINGS_PATH: &str = "(Nastavení → Bloky a skripty)";

/// Delší hláška o jediném rozšíření (dlouhý název) by ve stavovém řádku přišla o smysl.
const SINGLE_CHARS: usize = 90;

/// Upozornění na rozšíření do jednoho řádku; `problems` jsou hlášky podle rozšíření. Jedinou
/// hlášku ukáže celou, není-li moc dlouhá, jinak jen kolika rozšíření se to týká.
fn attention(problems: &[Vec<String>]) -> Option<String> {
    if problems.is_empty() {
        return None;
    }
    if let [only] = problems
        && let [message] = only.as_slice()
        && message.chars().count() <= SINGLE_CHARS
    {
        // Každá hláška říká, kde se to dá spravit.
        return Some(if message.contains(SETTINGS_PATH) {
            message.clone()
        } else {
            format!("{} {SETTINGS_PATH}", message.trim_end_matches('.'))
        });
    }
    let count = samar_core::plural(
        problems.len(),
        "rozšíření potřebuje pozornost",
        "rozšíření potřebují pozornost",
        "rozšíření potřebuje pozornost",
    );
    Some(format!("{count} {SETTINGS_PATH}"))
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
        let mut state = ExtensionState {
            checked: std::mem::take(&mut self.extensions.checked),
            ..ExtensionState::default()
        };
        // Jazyky vestavěných bloků poškozený soubor stejného názvu nepřevezme.
        let blocks = self.modules.blocks();
        // V otevřeném Nastavení stav souboru i oprávnění nese položka a karta rozšíření.
        let in_settings = self.settings.is_some();
        let mut problems: Vec<Vec<String>> = Vec::new();
        let mut engine_error = None;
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
                                problems.push(vec![samar_script::unreadable_file(&name)]);
                                continue;
                            };
                            let hash = sha256_hex(&bytes);
                            let (enabled, permissions, mut found) =
                                workspace.extension(&name, &hash);
                            let rights = if in_settings {
                                Vec::new()
                            } else {
                                workspace.extension_rights_warnings(&name, permissions)
                            };
                            if enabled {
                                let result = host.load_bytes(&name, &bytes, permissions);
                                state.checked.insert(hash.clone(), result);
                            } else if !rights.is_empty() && !state.checked.contains_key(&hash) {
                                let result = host.check_bytes(&name, &bytes);
                                state.checked.insert(hash.clone(), result);
                            }
                            match state.problem(&hash) {
                                None => found.extend(rights),
                                Some(problem) if enabled => {
                                    let message = problem.message(&name);
                                    if !in_settings {
                                        found.push(message.clone());
                                    }
                                    if !blocks.contains(name.as_str()) {
                                        state.failed.insert(name, message);
                                    }
                                }
                                // Vypnuté rozšíření s vadným souborem nic nezkouší spustit.
                                Some(_) => {}
                            }
                            if !found.is_empty() {
                                problems.push(found);
                            }
                        }
                        state.languages = host.languages().map(ToOwned::to_owned).collect();
                        // Blok, který umí jiné rozšíření, vykreslí to.
                        let languages = &state.languages;
                        state.failed.retain(|name, _| !languages.contains(name));
                        state.languages.extend(state.failed.keys().cloned());
                        state.host = Some(host);
                    }
                    Err(error) => engine_error = Some(error),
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
        if let Some(notice) = engine_error.or_else(|| attention(&problems)) {
            self.notice = Some(notice);
        }
        // Otevřené Nastavení ukáže stav souborů, které se teď ověřily.
        self.refresh_hashes();
        self.rerun_scripts();
    }

    /// Otisky souborů všech rozšíření ve vaultu podle názvu. Soubor, jehož otisk ještě nezná,
    /// ověří; vypnutý modul soubory neověřuje.
    pub(super) fn check_extension_files(&mut self, vault: &Vault) -> BTreeMap<String, String> {
        let check = self.shown_modules().is_enabled(super::modules::EXTENSIONS);
        let mut fresh = None;
        let mut hashes = BTreeMap::new();
        for (name, file) in extension_files(vault) {
            let Ok(bytes) = std::fs::read(file) else {
                continue;
            };
            let hash = sha256_hex(&bytes);
            if check && !self.extensions.checked.contains_key(&hash) {
                if self.extensions.host.is_none() && fresh.is_none() {
                    fresh = Extensions::new(wasm_cache_dir().as_deref()).ok();
                }
                let host = self.extensions.host.as_ref().or(fresh.as_ref());
                if let Some(result) = host.map(|host| host.check_bytes(&name, &bytes)) {
                    self.extensions.checked.insert(hash.clone(), result);
                }
            }
            hashes.insert(name, hash);
        }
        hashes
    }
}

/// Ukázkové rozšíření pro testy.
#[cfg(test)]
pub(super) fn example() -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/extensions/slova.wasm");
    std::fs::read(path).unwrap()
}

/// Ukázkové rozšíření s krátkou poznámkou navíc: platný soubor s jiným otiskem.
#[cfg(test)]
pub(super) fn example_with(note: &str) -> Vec<u8> {
    let mut bytes = example();
    // Vlastní sekce komponenty: druh 0, délka, délka názvu, název, obsah.
    let size = u8::try_from(note.len() + 2).unwrap();
    assert!(size < 128, "delší sekce by potřebovala víc bajtů délky");
    bytes.extend([0, size, 1, b't']);
    bytes.extend(note.as_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Message;
    use crate::app::tests::{app, vault_dir};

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
        // Dvě hlášky k jednomu rozšíření by se do řádku nevešly.
        assert_eq!(
            notice,
            "1 rozšíření potřebuje pozornost (Nastavení → Bloky a skripty)"
        );
        app.open_note("a.md");
        let _ = app.update(Message::Noop);
        assert!(
            output(&app)[0].starts_with("Soubor rozšíření ještě není schválený."),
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
        assert_eq!(
            notice,
            "Rozšíření slova se změnilo, schval novou verzi (Nastavení → Bloky a skripty)"
        );
        changed.open_note("a.md");
        let _ = changed.update(Message::Noop);
        assert!(
            output(&changed)[0].starts_with(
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

    /// Vault se soubory rozšíření `files` a poznámkou `a.md`.
    fn vault_with(files: &[(&str, &[u8])], config: &str, note: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[("global.toml", config), ("a.md", note)]);
        let folder = dir.path().join(EXTENSIONS_FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        for (name, bytes) in files {
            std::fs::write(folder.join(format!("{name}.wasm")), bytes).unwrap();
        }
        let mut app = app();
        app.global_config = Some(dir.path().join("global.toml"));
        (dir, app)
    }

    #[test]
    fn a_damaged_file_explains_itself_in_its_block() {
        let note = "```zly\nx\n```\n";
        let config = "[extensions.zly]\nread = true\n";
        let (dir, mut app) = vault_with(&[("zly", b"text")], config, note);
        let _ = app.open_vault(dir.path());
        let damaged = "Soubor zly.wasm je poškozený nebo to není rozšíření.";
        let notice =
            "Soubor zly.wasm je poškozený nebo to není rozšíření (Nastavení → Bloky a skripty)";
        assert_eq!(app.notice.as_deref(), Some(notice));
        app.open_note("a.md");
        let _ = app.update(Message::Noop);
        assert_eq!(output(&app), [damaged]);

        // Vypnuté rozšíření nic nehlásí a blok je obyčejný kód.
        let off = format!("{config}enabled = false\n");
        let (dir, mut app) = vault_with(&[("zly", b"text")], &off, note);
        let _ = app.open_vault(dir.path());
        assert_eq!(app.notice, None);
        assert!(app.extensions.languages.is_empty());

        // Vestavěný blok stejného názvu poškozený soubor nepřevezme.
        let (dir, mut app) = vault_with(&[("query", b"text")], "", note);
        let _ = app.open_vault(dir.path());
        assert!(app.modules.blocks().contains("query"));
        assert!(app.extensions.languages.is_empty());
    }

    #[test]
    fn problems_make_one_short_notice_that_opening_a_note_keeps() {
        let bad: &[u8] = b"text";
        let summary =
            |count: &str| Some(format!("{count} pozornost (Nastavení → Bloky a skripty)"));
        let names = ["a", "b", "c", "d", "e"];
        for (count, expected) in [
            (2, summary("2 rozšíření potřebují")),
            (3, summary("3 rozšíření potřebují")),
            (5, summary("5 rozšíření potřebuje")),
        ] {
            let files: Vec<(&str, &[u8])> =
                names[..count].iter().map(|name| (*name, bad)).collect();
            let (dir, mut app) = vault_with(&files, "", "x");
            // Vault otevřený sám i s poznámkou z příkazového řádku.
            let _ = app.open_from_argument(dir.path());
            assert_eq!(app.notice, expected);
            app.notice = None;
            let _ = app.open_from_argument(&dir.path().join("a.md"));
            assert_eq!(app.editor.editor().text(), "x");
            assert_eq!(app.notice, expected);
        }
        // Dlouhý název by se s konkrétní hláškou do řádku nevešel.
        let long = "x".repeat(80);
        let (dir, mut app) = vault_with(&[(&long, bad)], "", "x");
        let _ = app.open_vault(dir.path());
        assert_eq!(app.notice, summary("1 rozšíření potřebuje"));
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
