//! Šablony ve složce šablon vaultu (`[templates] folder`, výchozí `.samar/templates`): seznam
//! a bezpečné čtení. Vyplnění šablony je v crate `samar-template`.
//!
//! Šablona nesmí vést mimo vault: symbolické odkazy se přeskakují a složka šablon i soubor se
//! ověřují po rozbalení cesty (`canonicalize`).

use std::path::{Path, PathBuf};

use crate::error::VaultError;
use crate::text_format::normalized;
use crate::vault::Vault;

/// Nejhlubší zanoření podsložek, které se ještě prochází.
const MAX_DEPTH: usize = 8;

/// Proč šablonu nejde přečíst.
#[derive(Debug, thiserror::Error)]
pub enum TemplateError {
    /// Šablona neexistuje (nebo nejde přečíst).
    #[error("Šablona „{name}“ neexistuje ({path}).")]
    Missing { name: String, path: String },
    /// Šablona je symbolický odkaz nebo vede mimo vault.
    #[error("Šablona „{0}“ vede mimo vault.")]
    Outside(String),
    /// Chyba vaultu (neplatná cesta, kořen nejde rozbalit).
    #[error("{0}")]
    Vault(#[from] VaultError),
}

/// Složka šablon na disku, je-li uvnitř vaultu (i po rozbalení symbolických odkazů).
fn templates_dir(vault: &Vault, folder: &str) -> Option<PathBuf> {
    let dir = vault.resolve(folder).ok()?;
    let root = std::fs::canonicalize(vault.root()).ok()?;
    let real = std::fs::canonicalize(&dir).ok()?;
    real.starts_with(&root).then_some(real)
}

fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        // `file_type` symlink nenásleduje.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if kind.is_dir() && depth < MAX_DEPTH {
            walk(&entry.path(), &relative, depth + 1, out);
        } else if !kind.is_file() {
            continue;
        } else if let Some(stem) = relative
            .strip_suffix(".md")
            .or_else(|| relative.strip_suffix(".MD"))
        {
            out.push(stem.to_owned());
        }
    }
}

/// Názvy šablon (cesty `.md` souborů ve složce šablon `folder` bez přípony), seřazené podle
/// české abecedy bez ohledu na velikost písmen. Symbolické odkazy se přeskakují a zanoření je
/// omezené. Chybějící složka šablon = prázdný seznam.
pub fn template_names(vault: &Vault, folder: &str) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(dir) = templates_dir(vault, folder) {
        walk(&dir, "", 0, &mut names);
    }
    names.sort_by_cached_key(|name| crate::collate::path_key(name));
    names
}

/// Text šablony `name` (cesta ve složce šablon `folder` bez `.md`) s konci řádků `\n` a bez
/// BOM. Soubor nesmí být symbolický odkaz ani vést (přes odkazovanou složku) mimo vault.
pub fn read_template(vault: &Vault, folder: &str, name: &str) -> Result<String, TemplateError> {
    let path = format!("{folder}/{name}.md");
    let missing = || TemplateError::Missing {
        name: name.to_owned(),
        path: path.clone(),
    };
    let absolute = vault.resolve(&path)?;
    let link = std::fs::symlink_metadata(&absolute).map_err(|_| missing())?;
    let root = std::fs::canonicalize(vault.root()).map_err(|error| VaultError::Io {
        path: vault.root().to_owned(),
        source: error,
    })?;
    let real = std::fs::canonicalize(&absolute).map_err(|_| missing())?;
    if link.file_type().is_symlink() || !real.starts_with(&root) {
        return Err(TemplateError::Outside(name.to_owned()));
    }
    std::fs::read_to_string(&real)
        .map(|raw| normalized(&raw))
        .map_err(|_| missing())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let file = dir.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault)
    }

    #[test]
    fn templates_are_listed_sorted_and_read_normalized() {
        let (_dir, vault) = vault_with(&[
            (".samar/templates/schůzka.md", "\u{feff}a\r\nb\r\n"),
            (".samar/templates/Den.md", "# {{date}}"),
            (".samar/templates/práce/projekt.md", "p"),
            (".samar/templates/obrázek.png", ""),
        ]);
        let folder = crate::TEMPLATES_FOLDER;
        assert_eq!(
            template_names(&vault, folder),
            ["Den", "práce/projekt", "schůzka"]
        );
        assert_eq!(read_template(&vault, folder, "schůzka").unwrap(), "a\nb\n");
        assert_eq!(read_template(&vault, folder, "práce/projekt").unwrap(), "p");
        assert!(matches!(
            read_template(&vault, folder, "chybí"),
            Err(TemplateError::Missing { .. })
        ));
        assert!(template_names(&vault, "Šablony").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_out_of_the_vault_are_not_templates() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("tajné.md"), "tajné").unwrap();
        let (dir, vault) = vault_with(&[(".samar/templates/ok.md", "x")]);
        let templates = dir.path().join(".samar/templates");
        std::os::unix::fs::symlink(outside.path().join("tajné.md"), templates.join("ven.md"))
            .unwrap();
        std::os::unix::fs::symlink(outside.path(), templates.join("složka")).unwrap();
        let folder = crate::TEMPLATES_FOLDER;
        assert_eq!(template_names(&vault, folder), ["ok"]);
        assert!(read_template(&vault, folder, "ven").is_err());
        assert!(read_template(&vault, folder, "složka/tajné").is_err());
        assert_eq!(read_template(&vault, folder, "ok").unwrap(), "x");
    }
}
