use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::VaultError;

const SAMAR_DIR: &str = ".samar";

/// Název složky cache vaultu: název vaultu a otisk jeho cesty (FNV-1a, stálý mezi verzemi),
/// takže dva vaulty se stejným názvem se nepotkají.
fn cache_key(root: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in root.to_string_lossy().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let name: String = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    format!("{name}-{hash:016x}")
}

/// Vault: složka s poznámkami. Konfigurace aplikace je ve `.samar/` (viz interní dokument Architektura).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    root: PathBuf,
    /// Cache (index, nedávné poznámky) mimo vault, viz [`Vault::with_cache_base`]; `None` =
    /// `.samar/cache` ve vaultu.
    cache: Option<PathBuf>,
}

impl Vault {
    /// Otevře složku jako vault a založí v ní chybějící části `.samar/`
    /// (`templates/`, `scripts/`, `extensions/`). Složku cache zakládá až index, který ji
    /// potřebuje. Existující soubory nemění.
    pub fn open(path: &Path) -> Result<Self, VaultError> {
        let root = fs::canonicalize(path).map_err(|e| VaultError::io(path, e))?;
        if !root.is_dir() {
            return Err(VaultError::NotADirectory(root));
        }
        let vault = Self { root, cache: None };
        for dir in [
            vault.samar_dir(),
            vault.templates_dir(),
            vault.scripts_dir(),
            vault.extensions_dir(),
        ] {
            fs::create_dir_all(&dir).map_err(|e| VaultError::io(dir, e))?;
        }
        Ok(vault)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Název vaultu = název složky.
    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    pub fn samar_dir(&self) -> PathBuf {
        self.root.join(SAMAR_DIR)
    }

    pub fn config_file(&self) -> PathBuf {
        self.samar_dir().join("config.toml")
    }

    pub fn theme_file(&self) -> PathBuf {
        self.samar_dir().join("theme.toml")
    }

    pub fn templates_dir(&self) -> PathBuf {
        self.samar_dir().join("templates")
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.samar_dir().join("scripts")
    }

    pub fn extensions_dir(&self) -> PathBuf {
        self.samar_dir().join("extensions")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.cache
            .clone()
            .unwrap_or_else(|| self.legacy_cache_dir())
    }

    /// Cache ve vaultu (`.samar/cache`): výchozí umístění a stará poloha před ADR 0050.
    pub fn legacy_cache_dir(&self) -> PathBuf {
        self.samar_dir().join("cache")
    }

    /// Je cache mimo vault (index se pak nesynchronizuje se složkou vaultu)?
    pub fn cache_is_external(&self) -> bool {
        self.cache.is_some()
    }

    /// Přesune cache do `base/vaults/<název>-<otisk cesty>` (např. `$XDG_CACHE_HOME/samar`),
    /// aby index nesynchronizoval Syncthing ani Nextcloud spolu s vaultem. Složku založí.
    pub fn with_cache_base(mut self, base: &Path) -> Result<Self, VaultError> {
        let dir = base.join("vaults").join(cache_key(&self.root));
        fs::create_dir_all(&dir).map_err(|e| VaultError::io(&dir, e))?;
        self.cache = Some(dir);
        Ok(self)
    }

    /// Převede cestu relativní k vaultu (oddělovač `/`) na absolutní.
    /// Odmítne absolutní cesty a `..`, aby se nedalo vyjít z vaultu.
    pub fn resolve(&self, relative: &str) -> Result<PathBuf, VaultError> {
        let outside = || VaultError::OutsideVault(relative.to_owned());
        let mut path = self.root.clone();
        let mut empty = true;
        for component in Path::new(relative).components() {
            match component {
                Component::Normal(part) => {
                    path.push(part);
                    empty = false;
                }
                Component::CurDir => {}
                _ => return Err(outside()),
            }
        }
        if empty { Err(outside()) } else { Ok(path) }
    }

    /// Cesta poznámky ke čtení: jako [`Vault::resolve`], ale odmítne skryté složky a soubory
    /// (`.samar`, `.git`…), jiné než `.md`, symbolický odkaz na soubor a cestu přes symlinkovanou
    /// složku mimo vault. Chrání před cestami z nedůvěryhodných souborů (config, záložky).
    pub fn resolve_note(&self, relative: &str) -> Result<PathBuf, VaultError> {
        let outside = || VaultError::OutsideVault(relative.to_owned());
        let path = self.resolve(relative)?;
        let hidden = Path::new(relative)
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.') && c != Component::CurDir);
        let markdown = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
        if hidden || !markdown {
            return Err(outside());
        }
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(outside()),
            Ok(_) | Err(_) => {}
        }
        let parent = path.parent().ok_or_else(outside)?;
        match fs::canonicalize(parent) {
            Ok(real) if real.starts_with(&self.root) => Ok(path),
            Ok(_) => Err(outside()),
            // Chybějící složka: čtení pak selže běžnou chybou souboru.
            Err(_) => Ok(path),
        }
    }

    /// Soubor ve vaultu podle cíle odkazu (např. obrázku): přesná cesta od kořene vaultu, jinak
    /// soubor s tímto názvem nebo koncem cesty, při shodě ten s nejkratší cestou. Skryté složky
    /// a symbolické odkazy se přeskočí, nic mimo vault se nevrátí.
    pub fn find_file(&self, target: &str) -> Option<PathBuf> {
        let target = target.trim().trim_start_matches("./");
        let visible = |path: &Path| {
            let relative = self.relative(path)?;
            let hidden = relative.split('/').any(|part| part.starts_with('.'));
            let link = fs::symlink_metadata(path).ok()?.file_type().is_symlink();
            let inside = fs::canonicalize(path.parent()?)
                .ok()?
                .starts_with(&self.root);
            (!hidden && !link && inside && path.is_file()).then(|| path.to_path_buf())
        };
        if let Some(found) = self.resolve(target).ok().and_then(|path| visible(&path)) {
            return Some(found);
        }
        let name = Path::new(target).file_name()?.to_str()?;
        let mut candidates = Vec::new();
        collect(&self.root, "", &mut candidates, &|file| file == name).ok()?;
        let suffix = format!("/{target}");
        let matches_path =
            |candidate: &&String| *candidate == target || candidate.ends_with(&suffix);
        let best = |list: Vec<&String>| {
            list.into_iter()
                .min_by_key(|path| (path.matches('/').count(), (*path).clone()))
                .cloned()
        };
        let by_path: Vec<&String> = candidates.iter().filter(matches_path).collect();
        let chosen = if by_path.is_empty() {
            best(candidates.iter().collect())
        } else {
            best(by_path)
        };
        chosen.and_then(|relative| self.resolve(&relative).ok().and_then(|path| visible(&path)))
    }

    /// Opak [`Vault::resolve`]: relativní cesta s `/`, nebo `None` mimo vault.
    pub fn relative(&self, absolute: &Path) -> Option<String> {
        let relative = absolute.strip_prefix(&self.root).ok()?;
        let parts: Vec<_> = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect();
        (!parts.is_empty()).then(|| parts.join("/"))
    }

    /// Všechny poznámky (`.md`) ve vaultu jako relativní cesty, řazené po částech cesty podle
    /// české abecedy bez ohledu na velikost písmen (`crate::collate`). Skryté soubory a složky
    /// (`.samar`, `.git`…) a symbolické odkazy se přeskočí.
    pub fn list_notes(&self) -> Result<Vec<String>, VaultError> {
        let mut notes = Vec::new();
        collect_notes(&self.root, "", &mut notes)?;
        notes.sort_by_cached_key(|path| crate::collate::path_key(path));
        Ok(notes)
    }

    /// Všechny viditelné soubory ve vaultu (poznámky i přílohy) jako relativní cesty,
    /// řazené jako [`Vault::list_notes`].
    pub fn list_files(&self) -> Result<Vec<String>, VaultError> {
        let mut files = Vec::new();
        collect(&self.root, "", &mut files, &|_| true)?;
        files.sort_by_cached_key(|path| crate::collate::path_key(path));
        Ok(files)
    }
}

impl Vault {
    /// Všechny viditelné složky ve vaultu jako relativní cesty, řazené jako poznámky.
    pub fn list_folders(&self) -> Result<Vec<String>, VaultError> {
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), VaultError> {
            let entries = fs::read_dir(dir).map_err(|e| VaultError::io(dir, e))?;
            for entry in entries {
                let entry = entry.map_err(|e| VaultError::io(dir, e))?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    continue;
                }
                let relative = format!("{prefix}{name}");
                walk(&entry.path(), &format!("{relative}/"), out)?;
                out.push(relative);
            }
            Ok(())
        }
        let mut folders = Vec::new();
        walk(&self.root, "", &mut folders)?;
        folders.sort_by_cached_key(|path| crate::collate::path_key(path));
        Ok(folders)
    }
}

fn collect_notes(dir: &Path, prefix: &str, notes: &mut Vec<String>) -> Result<(), VaultError> {
    collect(dir, prefix, notes, &is_markdown)
}

fn collect(
    dir: &Path,
    prefix: &str,
    notes: &mut Vec<String>,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(), VaultError> {
    let entries = fs::read_dir(dir).map_err(|e| VaultError::io(dir, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| VaultError::io(dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let relative = format!("{prefix}{name}");
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            collect(&entry.path(), &format!("{relative}/"), notes, wanted)?;
        } else if kind.is_file() && wanted(&name) {
            notes.push(relative);
        }
    }
    Ok(())
}

/// Poznámka je soubor `.md`; kresba Excalidraw `.excalidraw.md` je dokument, ne poznámka.
fn is_markdown(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        && !name.to_lowercase().ends_with(".excalidraw.md")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(vault: &Vault, relative: &str) {
        let path = vault.root().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn the_cache_can_live_outside_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(vault.cache_dir(), vault.samar_dir().join("cache"));
        assert!(!vault.cache_is_external());
        let moved = vault.clone().with_cache_base(base.path()).unwrap();
        assert!(moved.cache_is_external());
        assert!(moved.cache_dir().starts_with(base.path().join("vaults")));
        assert!(moved.cache_dir().is_dir());
        // Stejný vault dá stejnou složku, jiný se stejným názvem jinou.
        let again = Vault::open(dir.path())
            .unwrap()
            .with_cache_base(base.path())
            .unwrap();
        assert_eq!(again.cache_dir(), moved.cache_dir());
        let other_parent = tempfile::tempdir().unwrap();
        let name = dir.path().file_name().unwrap();
        fs::create_dir(other_parent.path().join(name)).unwrap();
        let other = Vault::open(&other_parent.path().join(name))
            .unwrap()
            .with_cache_base(base.path())
            .unwrap();
        assert_ne!(other.cache_dir(), moved.cache_dir());
    }

    #[test]
    fn find_file_prefers_exact_path_then_shortest_match_and_skips_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        touch(&vault, "Přílohy/a.png");
        touch(&vault, "Projekty/Přílohy/a.png");
        touch(&vault, "b.png");
        touch(&vault, ".samar/skryty.png");
        let found = |target: &str| vault.find_file(target).and_then(|p| vault.relative(&p));
        assert_eq!(found("Přílohy/a.png").as_deref(), Some("Přílohy/a.png"));
        assert_eq!(found("a.png").as_deref(), Some("Přílohy/a.png"));
        assert_eq!(
            found("Projekty/Přílohy/a.png").as_deref(),
            Some("Projekty/Přílohy/a.png")
        );
        assert_eq!(found("b.png").as_deref(), Some("b.png"));
        assert_eq!(found("skryty.png"), None);
        assert_eq!(found("../ven.png"), None);
        assert_eq!(found("nic.png"), None);
    }

    #[test]
    fn open_creates_samar_layout_and_keeps_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".samar")).unwrap();
        fs::write(dir.path().join(".samar/config.toml"), "a = 1").unwrap();

        let vault = Vault::open(dir.path()).unwrap();
        for sub in ["templates", "scripts", "extensions"] {
            assert!(vault.samar_dir().join(sub).is_dir(), "{sub}");
        }
        // Cache zakládá až index (a aplikace ji drží mimo vault, ADR 0050).
        assert!(!vault.samar_dir().join("cache").exists());
        assert_eq!(fs::read_to_string(vault.config_file()).unwrap(), "a = 1");
        // Opakované otevření nic nerozbije.
        Vault::open(dir.path()).unwrap();
        assert_eq!(vault.theme_file(), vault.root().join(".samar/theme.toml"));
    }

    #[test]
    fn open_rejects_files_and_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        fs::write(&file, "x").unwrap();
        assert!(matches!(
            Vault::open(&file),
            Err(VaultError::NotADirectory(_))
        ));
        assert!(matches!(
            Vault::open(&dir.path().join("není")),
            Err(VaultError::Io { .. })
        ));
    }

    #[test]
    fn resolve_stays_inside_vault() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(
            vault.resolve("Projekty/Samar.md").unwrap(),
            vault.root().join("Projekty").join("Samar.md")
        );
        assert_eq!(vault.resolve("./a.md").unwrap(), vault.root().join("a.md"));
        for bad in ["", ".", "../venku.md", "a/../../b.md", "/etc/passwd"] {
            assert!(
                matches!(vault.resolve(bad), Err(VaultError::OutsideVault(_))),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn relative_is_the_inverse_of_resolve() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let absolute = vault.resolve("Denní/2026-10-23.md").unwrap();
        assert_eq!(
            vault.relative(&absolute).as_deref(),
            Some("Denní/2026-10-23.md")
        );
        assert_eq!(vault.relative(vault.root()), None);
        assert_eq!(vault.relative(Path::new("/jinde/a.md")), None);
    }

    #[test]
    fn lists_only_visible_markdown_notes_sorted() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        for file in [
            "b.md",
            "Á.md",
            "a.MD",
            "Projekty/Samar.md",
            "Přílohy/obrázek.svg",
            ".samar/cache/x.md",
            ".git/info.md",
            ".skryté.md",
            "poznámky.txt",
        ] {
            touch(&vault, file);
        }
        assert_eq!(
            vault.list_notes().unwrap(),
            ["a.MD", "Á.md", "b.md", "Projekty/Samar.md"]
        );
    }

    #[test]
    fn name_is_the_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("Můj vault");
        fs::create_dir(&sub).unwrap();
        assert_eq!(Vault::open(&sub).unwrap().name(), "Můj vault");
    }

    #[test]
    fn resolve_note_refuses_hidden_non_markdown_and_symlinked_paths() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("tajne.md"), "x").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        fs::write(dir.path().join("a.md"), "x").unwrap();
        std::os::unix::fs::symlink(outside.path().join("tajne.md"), dir.path().join("odkaz.md"))
            .unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("slozka")).unwrap();

        assert!(vault.resolve_note("a.md").is_ok());
        assert!(vault.resolve_note("nova/chybi.md").is_ok());
        for refused in [
            "odkaz.md",
            "slozka/tajne.md",
            ".samar/config.toml",
            ".git/x.md",
            "a.txt",
            "../a.md",
            "/etc/passwd",
        ] {
            assert!(vault.resolve_note(refused).is_err(), "{refused}");
        }
    }
}
